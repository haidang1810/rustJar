//! j2me-core: a small JVM for CLDC 1.1 / MIDP 2.0 games.
//!
//! Rules (see the design report, section 4):
//! - The core never touches the OS (windows, audio, network, clock). The host feeds input and
//!   virtual time in and receives output (frames, audio events, console text).
//! - No global mutable state: everything lives in [`Vm`].

mod analyze;
pub mod audio;
mod class;
mod classfile;
mod decode;
mod gc;
mod heap;
mod call;
mod inspect;
mod interp;
mod jar;
mod natives;
mod platform;
mod png;
mod sched;
mod snapshot;
mod thin;
mod value;

use std::collections::{HashMap, HashSet, VecDeque};
use std::hash::{BuildHasherDefault, Hasher};

/// A fast non-cryptographic hasher (the Firefox/rustc "Fx" hash). VM tables are keyed by
/// small integers and class names the game cannot choose adversarially; SipHash showed up
/// in hot paths (string allocation, interface calls).
#[derive(Default, Clone, Copy)]
pub(crate) struct FxHasher(u64);

impl Hasher for FxHasher {
    #[inline]
    fn write(&mut self, bytes: &[u8]) {
        for chunk in bytes.chunks(8) {
            let mut b = [0u8; 8];
            b[..chunk.len()].copy_from_slice(chunk);
            self.add(u64::from_le_bytes(b));
        }
    }
    #[inline]
    fn write_u8(&mut self, i: u8) {
        self.add(i as u64);
    }
    #[inline]
    fn write_u16(&mut self, i: u16) {
        self.add(i as u64);
    }
    #[inline]
    fn write_u32(&mut self, i: u32) {
        self.add(i as u64);
    }
    #[inline]
    fn write_u64(&mut self, i: u64) {
        self.add(i);
    }
    #[inline]
    fn write_usize(&mut self, i: usize) {
        self.add(i as u64);
    }
    #[inline]
    fn write_i32(&mut self, i: i32) {
        self.add(i as u32 as u64);
    }
    #[inline]
    fn finish(&self) -> u64 {
        self.0
    }
}

impl FxHasher {
    #[inline]
    fn add(&mut self, w: u64) {
        self.0 = (self.0.rotate_left(5) ^ w).wrapping_mul(0x51_7c_c1_b7_27_22_0a_95);
    }
}

pub(crate) type FxMap<K, V> = HashMap<K, V, BuildHasherDefault<FxHasher>>;
pub(crate) type FxSet<K> = HashSet<K, BuildHasherDefault<FxHasher>>;

/// The Java part of the class library.
pub(crate) static RT_JAR: &[u8] = include_bytes!("../rt/rt.jar");

pub use analyze::{analyze, find_midlets, Report};
pub use jar::{ClassPath, ClassSource, Jar, Storage};
pub use platform::{font, keys, Glyph, Input, MemPlatform, NetStatus, Platform};
pub use value::{ObjId, Value, VmError};

use class::{Class, ClassId, SelectorId};
use heap::{Heap, JStr};
use interp::Thread;

/// Which console stream a piece of text was written to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConsoleStream {
    Out,
    Err,
}

/// Implemented by the shell (desktop window or headless runner).
pub trait Host {
    /// Text the game printed with `System.out` / `System.err`.
    fn console(&mut self, stream: ConsoleStream, text: &str);

    /// A finished frame (opaque ARGB, `width * height` pixels).
    fn frame(&mut self, _argb: &[u32], _width: u32, _height: u32) {}
}

/// When the host should call [`Vm::run_until`] again.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Wake {
    /// Call again at this virtual time (may be "now": the time slice ran out).
    At(u64),
    /// All threads wait for input.
    OnInput,
    /// The program has finished.
    Exited,
}

#[derive(Debug, Clone)]
pub struct VmConfig {
    /// Instructions executed per `run_until` call before control returns to the host.
    pub slice_insns: u64,
    /// Instructions a thread may run before the scheduler switches to the next one.
    pub quantum_insns: u64,
    /// The GC runs when the heap grows past at least this many bytes (see `gc_growth_div`).
    pub gc_min_bytes: usize,
    /// Call the displayable's paint() at most once per this many ms of game time (0: on every
    /// repaint). For headless runs nobody watches: fewer paints, less CPU.
    pub paint_interval_ms: u64,
    /// Skip the pixel work of drawing on the screen (the game's paint code still runs).
    pub skip_screen_pixels: bool,
    /// Stop with an error when live data stays above this many bytes after a collection
    /// (0: no limit). Protects a server from a game that leaks memory.
    pub max_heap_bytes: usize,
    /// After a collection, collect again once the heap grows by live/`gc_growth_div` (and at
    /// least to `gc_min_bytes`). Smaller headroom means less garbage held between collections.
    pub gc_growth_div: usize,
    /// Heap size reported by `Runtime.totalMemory()`.
    pub reported_heap_bytes: usize,
    /// Wall-clock time (ms since 1970) at virtual time 0; `System.currentTimeMillis()` adds to it.
    pub epoch_ms: u64,
    /// Maximum Java call depth before StackOverflowError.
    pub max_frames: usize,
    /// System properties visible through `System.getProperty`.
    pub properties: Vec<(String, String)>,
    /// Screen size reported to MIDlets.
    pub screen_width: u32,
    pub screen_height: u32,
    /// MIDlet properties (from a JAD); they take precedence over the jar manifest.
    pub app_properties: Vec<(String, String)>,
    /// Measure time spent in GC and in each native method (see [`Vm::profile_report`]).
    pub profile: bool,
    /// Drop decoded code of methods not called for this many virtual seconds (None: keep all;
    /// Some(0): drop everything not running at every time slice, for tests).
    pub code_evict_secs: Option<u32>,
    /// Print every exception when it is thrown, even if the game catches it (debugging).
    pub trace_exceptions: bool,
    /// Print calls (with arguments) to these methods, given as "pkg.Class.method" (debugging).
    pub log_calls: Vec<String>,
    /// Report writes to these instance fields, "pkg.Class.field" (debugging).
    pub watch_fields: Vec<String>,
}

impl Default for VmConfig {
    fn default() -> Self {
        VmConfig {
            slice_insns: 1_000_000,
            quantum_insns: 1_000_000,
            gc_min_bytes: 1 << 20,
            paint_interval_ms: 0,
            skip_screen_pixels: false,
            max_heap_bytes: 0,
            gc_growth_div: 8,
            reported_heap_bytes: 32 << 20,
            epoch_ms: 0,
            max_frames: 2048,
            properties: vec![
                ("microedition.platform".into(), "MicroEmulator".into()),
                ("microedition.configuration".into(), "CLDC-1.1".into()),
                ("microedition.profiles".into(), "MIDP-2.0".into()),
                ("microedition.encoding".into(), "UTF-8".into()),
                ("microedition.locale".into(), "vi-VN".into()),
            ],
            screen_width: 240,
            screen_height: 320,
            app_properties: Vec::new(),
            profile: false,
            trace_exceptions: false,
            code_evict_secs: Some(30),
            log_calls: Vec::new(),
            watch_fields: Vec::new(),
        }
    }
}

pub struct Vm {
    pub(crate) config: VmConfig,
    pub(crate) source: Box<dyn ClassSource>,
    /// Built-in class library written in Java (rt/src, compiled by tools/build-rt.sh).
    pub(crate) rt: Jar,
    pub(crate) classes: Vec<Class>,
    pub(crate) class_by_name: FxMap<Box<str>, ClassId>,
    pub(crate) loading: FxSet<Box<str>>,
    pub(crate) selectors: FxMap<Box<str>, SelectorId>,
    pub(crate) heap: Heap,
    pub(crate) interned: FxMap<JStr, ObjId>,
    pub(crate) pending_string_consts: Vec<(ClassId, u16, u16)>,
    pub(crate) threads: Vec<Thread>,
    pub(crate) now_ms: u64,
    pub(crate) out_buf: String,
    pub(crate) err_buf: String,
    pub(crate) exited: bool,
    /// Depth of native-to-Java callbacks (`invoke_nested`); threads cannot block or switch inside one.
    pub(crate) nest: u32,
    pub(crate) next_tid: u32,
    /// Round-robin position in `threads`.
    pub(crate) rr: usize,
    pub(crate) gc_next: usize,
    pub(crate) gc_requested: bool,
    /// Live bytes right after the last GC.
    pub(crate) gc_live: usize,
    pub(crate) gc_count: u32,
    pub(crate) sel_clinit: SelectorId,
    pub(crate) sel_to_string: SelectorId,
    /// Instructions executed so far (statistics).
    pub(crate) insn_count: u64,
    pub(crate) platform: Box<dyn Platform>,
    /// MIDP events waiting for the event thread: (type, a, b).
    pub(crate) events: VecDeque<[i32; 3]>,
    /// The last finished frame, and whether the host has not seen it yet.
    pub(crate) frame: Vec<u32>,
    pub(crate) frame_ready: bool,
    pub(crate) glyphs: FxMap<(i32, u16), Glyph>,
    pub(crate) font_cache: FxMap<i32, (i32, i32)>,
    /// Resources read from the jar, most recent last, and their total size (games read the
    /// same files again and again; each read used to inflate them anew).
    pub(crate) resources: std::collections::VecDeque<(Box<str>, std::rc::Rc<[u8]>)>,
    pub(crate) resources_bytes: usize,
    /// Loaded sounds by MMAPI player handle (shared with the platform; kept for save states).
    pub(crate) sounds: FxMap<i32, audio::Sound>,
    pub(crate) next_sound: i32,
    /// The screen's pixel array (found at the first flush), for skip_screen_pixels.
    pub(crate) screen_obj: Option<ObjId>,
    /// Game time of the last paint allowed by paint_interval_ms.
    pub(crate) last_paint_ms: Option<u64>,
    /// Main attributes of the jar manifest, read on first use.
    pub(crate) manifest: Option<Vec<(String, String)>>,
    pub(crate) prof: Option<Box<Profile>>,
    /// java/lang/String and the primitive array classes, once loaded (hot in allocation).
    pub(crate) string_class_id: Option<ClassId>,
    /// Virtual seconds, for code eviction (`Code::last_used`).
    pub(crate) code_clock: u32,
    /// Code of the methods of the class most recently read back from its class file.
    pub(crate) code_cache: Option<CodeCache>,
    pub(crate) next_evict: u32,
    pub(crate) prim_array_classes: [Option<ClassId>; 9],
}

/// A class and the (name, descriptor, code) of its methods, read back from its class file.
pub(crate) type CodeCache = (ClassId, Vec<(Box<str>, Box<str>, Option<classfile::CodeAttr>)>);

/// Time measurements, when `VmConfig::profile` is set.
#[derive(Default)]
pub(crate) struct Profile {
    pub natives: HashMap<class::MethodId, (u64, u64)>,
    pub gc_ns: u64,
    /// Samples (one per 1024 instructions) by running method and by instruction.
    pub methods: HashMap<class::MethodId, u64>,
    pub ops: HashMap<String, u64>,
    /// Instruction and the next one in the code (candidates for fusing).
    pub pairs: HashMap<String, u64>,
    /// Instructions run by the general path (`step`), by instruction.
    pub slow: u64,
    pub slow_ops: HashMap<String, u64>,
}

impl Vm {
    pub fn new(source: Box<dyn ClassSource>, config: VmConfig) -> Vm {
        let mut vm = Vm {
            config,
            source,
            rt: Jar::new(Box::new(RT_JAR)).expect("embedded rt.jar is valid"),
            classes: Vec::new(),
            class_by_name: FxMap::default(),
            loading: FxSet::default(),
            selectors: FxMap::default(),
            heap: Heap::default(),
            interned: FxMap::default(),
            pending_string_consts: Vec::new(),
            threads: Vec::new(),
            now_ms: 0,
            out_buf: String::new(),
            err_buf: String::new(),
            exited: false,
            nest: 0,
            next_tid: 1,
            rr: 0,
            gc_next: 0,
            gc_requested: false,
            gc_live: 0,
            gc_count: 0,
            sel_clinit: 0,
            sel_to_string: 0,
            insn_count: 0,
            platform: Box::new(MemPlatform::default()),
            events: VecDeque::new(),
            frame: Vec::new(),
            frame_ready: false,
            glyphs: FxMap::default(),
            font_cache: FxMap::default(),
            sounds: FxMap::default(),
            resources: Default::default(),
            resources_bytes: 0,
            next_sound: 1,
            screen_obj: None,
            last_paint_ms: None,
            manifest: None,
            prof: None,
            string_class_id: None,
            code_clock: 0,
            code_cache: None,
            next_evict: 0,
            prim_array_classes: [None; 9],
        };
        if vm.config.profile {
            vm.prof = Some(Box::default());
        }
        vm.gc_next = vm.config.gc_min_bytes;
        vm.sel_clinit = vm.selector("<clinit>", "()V");
        vm.sel_to_string = vm.selector("toString", "()Ljava/lang/String;");
        vm
    }

    /// Start `public static void main(String[])` of a class (used for tests and plain CLDC programs).
    pub fn start_main(&mut self, class_name: &str) -> Result<(), VmError> {
        let class_name = class_name.replace('.', "/");
        let c = self.load_class(&class_name)?;
        let sel = self.selector("main", "([Ljava/lang/String;)V");
        let idx = self
            .class(c)
            .find_method(sel)
            .ok_or_else(|| VmError::Link(format!("{class_name} has no main(String[])")))?;
        let arr_class = self.load_class("[Ljava/lang/String;")?;
        let args = self.heap.alloc(arr_class, heap::ObjKind::ArrRef(Default::default()));
        let mut t = self.new_thread(None);
        t.values.push(Value::Ref(Some(args)));
        let m = class::MethodId { class: c, index: idx };
        self.push_frame(&mut t, m).map_err(|f| match f {
            value::Flow::Error(e) => e,
            _ => VmError::Link("exception while starting main".into()),
        })?;
        // Initialize the main class before main runs (its <clinit> frame goes on top).
        match self.ensure_init(&mut t, c) {
            Ok(_) => {}
            Err(value::Flow::Error(e)) => return Err(e),
            Err(_) => return Err(VmError::Link("exception while initializing main class".into())),
        }
        self.threads.push(t);
        Ok(())
    }

    /// Run until the virtual time `now_ms` or until the time slice is used up.
    pub fn run_until(&mut self, now_ms: u64, host: &mut dyn Host) -> Result<Wake, VmError> {
        self.now_ms = now_ms;
        self.code_clock = (now_ms / 1000) as u32;
        match self.config.code_evict_secs {
            Some(0) => self.evict_cold_code(0),
            Some(idle) if self.code_clock >= self.next_evict => {
                // Every 10 s, drop decoded code that has not run for `idle` seconds.
                self.next_evict = self.code_clock + 10;
                if self.code_clock >= idle {
                    self.evict_cold_code(idle);
                }
            }
            _ => {}
        }
        for h in self.platform.audio_finished() {
            self.post_event([natives::media::EV_MEDIA, h, natives::media::END_OF_MEDIA]);
        }
        let result = self.run_slice();
        self.platform.net_flush();
        self.flush_console(host);
        if self.frame_ready {
            self.frame_ready = false;
            host.frame(&self.frame, self.config.screen_width, self.config.screen_height);
        }
        result
    }

    fn flush_console(&mut self, host: &mut dyn Host) {
        if !self.out_buf.is_empty() {
            host.console(ConsoleStream::Out, &self.out_buf);
            self.out_buf.clear();
        }
        if !self.err_buf.is_empty() {
            host.console(ConsoleStream::Err, &self.err_buf);
            self.err_buf.clear();
        }
    }

    /// Start a MIDlet: `class_name`, or the first `MIDlet-1` entry of the manifest.
    /// Its class initializer and constructor run on the boot thread, which then calls
    /// `startApp()` and becomes the MIDP event thread.
    pub fn start_midlet(&mut self, class_name: Option<&str>) -> Result<(), VmError> {
        let name = match class_name {
            Some(n) => n.to_string(),
            None => {
                let m = self.app_property("MIDlet-1").ok_or_else(|| VmError::Link("no MIDlet-1 in the manifest".into()))?;
                m.rsplit(',').next().unwrap_or("").trim().to_string()
            }
        };
        let name = name.replace('.', "/");
        let c = self.load_class(&name)?;
        let launcher = self.load_class("javax/microedition/midlet/Launcher")?;
        let mut t = self.new_thread(None);
        // Only one thread exists yet, so class initializers can run to completion here.
        for k in [launcher, c] {
            match self.init_class_nested(&mut t, k) {
                Ok(()) => {}
                Err(value::Flow::Throw(ex)) => {
                    self.report_uncaught(&mut t, ex);
                    return Err(VmError::Link(format!("exception while initializing {name}")));
                }
                Err(value::Flow::Error(e)) => return Err(e),
                Err(value::Flow::Yield) => return Err(VmError::Link("class initializer yielded".into())),
            }
        }
        let o = self.alloc_instance(c);
        let run = self.selector("run", "(Ljavax/microedition/midlet/MIDlet;)V");
        let init = self.selector("<init>", "()V");
        let run = self.class(launcher).find_method(run).ok_or_else(|| VmError::Link("Launcher.run missing".into()))?;
        let init = self.class(c).find_method(init).ok_or_else(|| VmError::Link(format!("{name} has no <init>()")))?;
        let to_err = |f: value::Flow| match f {
            value::Flow::Error(e) => e,
            _ => VmError::Link("cannot start the MIDlet".into()),
        };
        // Frames run top first: the constructor, then Launcher.run(midlet).
        t.push(Value::Ref(Some(o)));
        self.push_frame(&mut t, class::MethodId { class: launcher, index: run }).map_err(to_err)?;
        t.push(Value::Ref(Some(o)));
        self.push_frame(&mut t, class::MethodId { class: c, index: init }).map_err(to_err)?;
        self.threads.push(t);
        Ok(())
    }

    /// A MIDlet attribute: from the JAD (config) first, then the jar manifest.
    pub fn app_property(&mut self, key: &str) -> Option<String> {
        if let Some((_, v)) = self.config.app_properties.iter().find(|(k, _)| k == key) {
            return Some(v.clone());
        }
        if self.manifest.is_none() {
            let text = self.source.read("META-INF/MANIFEST.MF").unwrap_or_default();
            self.manifest = Some(parse_manifest(&String::from_utf8_lossy(&text)));
        }
        self.manifest.as_ref()?.iter().find(|(k, _)| k == key).map(|(_, v)| v.clone())
    }

    /// Load and link a class without initializing it (compatibility checks).
    pub fn preload(&mut self, class_name: &str) -> Result<(), VmError> {
        self.load_class(&class_name.replace('.', "/")).map(|_| ())
    }

    /// GC time and the most expensive native methods (empty unless `VmConfig::profile`).
    /// Images by storage: palette, ARGB (and how many of those use at most 256 colors).
    fn image_report(&self) -> String {
        use crate::heap::ObjKind;
        let Some(&img) = self.class_by_name.get("javax/microedition/lcdui/Image") else { return String::new() };
        let (Some(px), Some(mutable)) = (self.instance_field_slot(img, "px"), self.instance_field_slot(img, "mutable")) else {
            return String::new();
        };
        // [count, bytes] for: palette, ARGB mutable, ARGB immutable, ARGB immutable <= 256 colors
        let mut k = [[0usize; 2]; 4];
        let mut big: Vec<(usize, usize, bool)> = Vec::new();
        for (i, slot) in self.heap.slots().iter().enumerate() {
            let Some(o) = slot else { continue };
            if o.class != img {
                continue;
            }
            let id = value::ObjId::from_index(i);
            let Value::Ref(Some(p)) = self.get_field(id, px) else { continue };
            let is_mut = self.get_field(id, mutable) != Value::Int(0);
            match &self.heap.get(p).kind {
                ObjKind::ArrB(b) => {
                    k[0][0] += 1;
                    k[0][1] += b.len();
                }
                ObjKind::ArrS(b) => {
                    k[0][0] += 1;
                    k[0][1] += b.len() * 2;
                }
                ObjKind::ArrI(a) if is_mut => {
                    k[1][0] += 1;
                    k[1][1] += a.len() * 4;
                }
                ObjKind::ArrI(a) => {
                    k[2][0] += 1;
                    k[2][1] += a.len() * 4;
                    let mut colors = FxSet::default();
                    for &c in a.iter() {
                        colors.insert(c);
                        if colors.len() > 256 {
                            break;
                        }
                    }
                    let few = colors.len() <= 256;
                    if few {
                        k[3][0] += 1;
                        k[3][1] += a.len() * 4;
                    }
                    big.push((a.len() * 4, colors.len(), few));
                }
                _ => {}
            }
        }
        big.sort_by_key(|b| std::cmp::Reverse(b.0));
        let top: Vec<String> = big.iter().take(8).map(|(b, c, _)| format!("{}KB/{}{}", b / 1024, c.min(&257), if *c > 256 { "+" } else { "" })).collect();
        format!(
            "images: palette (1 or 2 bytes/pixel) {} ({} KB), ARGB mutable {} ({} KB), ARGB immutable {} ({} KB) of which <=256 colors {} ({} KB); biggest ARGB (size/colors): {}
",
            k[0][0], k[0][1] / 1024, k[1][0], k[1][1] / 1024, k[2][0], k[2][1] / 1024, k[3][0], k[3][1] / 1024, top.join(" ")
        )
    }

    /// A resource of the game jar (path without a leading '/'), through a small cache.
    pub(crate) fn read_resource(&mut self, path: &str) -> Option<std::rc::Rc<[u8]>> {
        const MAX_TOTAL: usize = 8 << 20;
        const MAX_ONE: usize = 1 << 20;
        if let Some(i) = self.resources.iter().position(|(p, _)| &**p == path) {
            let e = self.resources.remove(i).expect("present");
            let data = e.1.clone();
            self.resources.push_back(e);
            return Some(data);
        }
        let data: std::rc::Rc<[u8]> = self.source.read(path)?.into();
        if data.len() <= MAX_ONE {
            self.resources_bytes += data.len();
            self.resources.push_back((path.into(), data.clone()));
            while self.resources_bytes > MAX_TOTAL {
                let Some((_, old)) = self.resources.pop_front() else { break };
                self.resources_bytes -= old.len();
            }
        }
        Some(data)
    }

    /// Rendering for whoever watches: paint at most every `paint_interval_ms` (0: always), and
    /// optionally skip the pixel work on the screen. Can change while the game runs.
    pub fn set_render(&mut self, paint_interval_ms: u64, skip_screen_pixels: bool) {
        self.config.paint_interval_ms = paint_interval_ms;
        self.config.skip_screen_pixels = skip_screen_pixels;
    }

    pub fn profile_report(&self) -> String {
        let Some(p) = &self.prof else { return String::new() };
        let mut rows: Vec<_> = p.natives.iter().collect();
        rows.sort_by_key(|(_, &(_, ns))| std::cmp::Reverse(ns));
        let mut out = format!(
            "gc: {} ms in {} collections, live after last GC {} KB, heap now {} KB, {} slots\n",
            p.gc_ns / 1_000_000,
            self.gc_count,
            self.gc_live / 1024,
            self.heap.bytes / 1024,
            self.heap.capacity()
        );
        out.push_str(&self.image_report());
        for t in &self.threads {
            out.push_str(&format!("thread {} {:?}\n", t.id, t.state));
            for f in t.frames.iter().rev().take(12) {
                let m = self.method(f.method);
                out.push_str(&format!("    at {}.{}{} pc={}\n", self.class(f.method.class).name, m.name, m.desc, f.pc));
            }
        }
        out.push_str(&format!(
            "arena: {} KB ({} bytes per slot); decoded code and metadata: see [meta]
",
            self.heap.arena_bytes() / 1024,
            std::mem::size_of::<Option<heap::Obj>>()
        ));
        out.push_str("heap by kind:");
        for (k, n, b) in self.heap.breakdown() {
            out.push_str(&format!(" {k} {n} objs {} KB;", b / 1024));
        }
        out.push('\n');
        let total: u64 = p.methods.values().sum::<u64>().max(1);
        let mut ms: Vec<_> = p.methods.iter().collect();
        ms.sort_by_key(|(_, &n)| std::cmp::Reverse(n));
        out.push_str("hot methods (share of interpreted instructions):\n");
        for (m, &n) in ms.iter().take(20) {
            let meth = self.method(**m);
            let size = match &meth.body {
                class::MethodBody::Bytecode(c) => c.insns.len(),
                _ => 0,
            };
            out.push_str(&format!(
                "{:>5.1}%  {}.{}{} ({} insns)\n",
                n as f64 * 100.0 / total as f64,
                self.class(m.class).name,
                meth.name,
                meth.desc,
                size
            ));
        }
        let mut ops: Vec<_> = p.ops.iter().collect();
        ops.sort_by_key(|(_, &n)| std::cmp::Reverse(n));
        out.push_str("instruction mix: ");
        for (op, &n) in ops.iter().take(25) {
            out.push_str(&format!("{op} {:.1}%, ", n as f64 * 100.0 / total as f64));
        }
        let mut pairs: Vec<_> = p.pairs.iter().collect();
        pairs.sort_by_key(|(_, &n)| std::cmp::Reverse(n));
        out.push_str("\ninstruction pairs: ");
        for (op, &n) in pairs.iter().take(30) {
            out.push_str(&format!("{op} {:.1}%, ", n as f64 * 100.0 / total as f64));
        }
        let mut slow: Vec<_> = p.slow_ops.iter().collect();
        slow.sort_by_key(|(_, &n)| std::cmp::Reverse(n));
        out.push_str(&format!("\ngeneral path: {} instructions; ", p.slow));
        for (op, &n) in slow.iter().take(20) {
            out.push_str(&format!("{op} {n}, "));
        }
        out.push_str("\nnatives:\n");
        for (m, &(n, ns)) in rows.iter().take(15) {
            let meth = self.method(**m);
            out.push_str(&format!(
                "{:>7} ms {:>9} calls  {}.{}{}\n",
                ns / 1_000_000,
                n,
                self.class(m.class).name,
                meth.name,
                meth.desc
            ));
        }
        out
    }

    /// Statistics for benchmarks and the status bar.
    pub fn stats(&self) -> Stats {
        Stats {
            insns: self.insn_count,
            objects: self.heap.count(),
            heap_bytes: self.heap.bytes,
            threads: self.threads.len(),
            classes: self.classes.len(),
            gc_count: self.gc_count,
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Stats {
    pub insns: u64,
    pub objects: usize,
    pub heap_bytes: usize,
    pub threads: usize,
    pub classes: usize,
    pub gc_count: u32,
}

/// Main attributes of a manifest or JAD ("Key: value", continuation lines start with a space).
pub fn parse_manifest(text: &str) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    for line in text.lines() {
        if let Some(rest) = line.strip_prefix(' ') {
            if let Some(last) = out.last_mut() {
                last.1.push_str(rest);
            }
            continue;
        }
        if line.trim().is_empty() {
            if !out.is_empty() {
                break; // end of the main section
            }
            continue;
        }
        if let Some((k, v)) = line.split_once(':') {
            out.push((k.trim().to_string(), v.trim().to_string()));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    #[test]
    fn manifest() {
        let m = super::parse_manifest("Manifest-Version: 1.0\r\nMIDlet-1: A, /i.png, com.x.\r\n Main\r\n\r\nName: y\r\n");
        assert_eq!(m[1], ("MIDlet-1".to_string(), "A, /i.png, com.x.Main".to_string()));
        assert_eq!(m.len(), 2);
    }
}
