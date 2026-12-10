//! j2me-emu: desktop shell.
//!
//! - `j2me-emu game.jar`: run a MIDlet in a window.
//! - `--shot`: run headless on a virtual clock and save frames (testing).
//! - `--main`: run a plain CLDC `main(String[])` class (tests, benchmarks).
//! - `--analyze`: report the APIs a jar needs that the VM lacks.

mod audio;
mod net;
mod platform;
mod shot;
#[cfg(windows)]
mod win;

use std::path::PathBuf;
use std::time::Instant;

use j2me_core::{ClassPath, ClassSource, ConsoleStream, Host, Jar, Storage, Vm, VmConfig, Wake};

/// A jar read from disk on demand: only its directory stays in memory.
struct FileStorage {
    file: std::fs::File,
    len: u64,
}

impl Storage for FileStorage {
    fn len(&self) -> u64 {
        self.len
    }
    fn read_at(&self, off: u64, buf: &mut [u8]) -> bool {
        let mut done = 0;
        while done < buf.len() {
            #[cfg(windows)]
            let r = std::os::windows::fs::FileExt::seek_read(&self.file, &mut buf[done..], off + done as u64);
            #[cfg(unix)]
            let r = std::os::unix::fs::FileExt::read_at(&self.file, &mut buf[done..], off + done as u64);
            match r {
                Ok(0) | Err(_) => return false,
                Ok(n) => done += n,
            }
        }
        true
    }
}

/// Peak working set and peak private bytes of this process, in KB (Windows only).
#[cfg(windows)]
pub(crate) fn peak_memory_kb() -> Option<(usize, usize, usize, usize)> {
    #[repr(C)]
    #[derive(Default)]
    struct Counters {
        cb: u32,
        page_fault_count: u32,
        peak_working_set: usize,
        working_set: usize,
        quota_peak_paged_pool: usize,
        quota_paged_pool: usize,
        quota_peak_non_paged_pool: usize,
        quota_non_paged_pool: usize,
        pagefile_usage: usize,
        peak_pagefile_usage: usize,
    }
    #[link(name = "kernel32")]
    extern "system" {
        fn GetCurrentProcess() -> isize;
        fn K32GetProcessMemoryInfo(process: isize, counters: *mut Counters, cb: u32) -> i32;
    }
    let mut c = Counters { cb: std::mem::size_of::<Counters>() as u32, ..Default::default() };
    // SAFETY: plain FFI call with a correctly sized, writable struct.
    let ok = unsafe { K32GetProcessMemoryInfo(GetCurrentProcess(), &mut c, c.cb) };
    (ok != 0).then_some((c.peak_working_set / 1024, c.peak_pagefile_usage / 1024, c.working_set / 1024, c.pagefile_usage / 1024))
}

#[cfg(not(windows))]
pub(crate) fn peak_memory_kb() -> Option<(usize, usize, usize, usize)> {
    None
}

/// Counts live heap bytes (for the memory report); otherwise the system allocator.
struct CountingAlloc;

pub(crate) static LIVE_BYTES: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

// SAFETY: forwards to the system allocator unchanged.
unsafe impl std::alloc::GlobalAlloc for CountingAlloc {
    unsafe fn alloc(&self, l: std::alloc::Layout) -> *mut u8 {
        LIVE_BYTES.fetch_add(l.size(), std::sync::atomic::Ordering::Relaxed);
        std::alloc::System.alloc(l)
    }
    unsafe fn dealloc(&self, p: *mut u8, l: std::alloc::Layout) {
        LIVE_BYTES.fetch_sub(l.size(), std::sync::atomic::Ordering::Relaxed);
        std::alloc::System.dealloc(p, l)
    }
    unsafe fn realloc(&self, p: *mut u8, l: std::alloc::Layout, n: usize) -> *mut u8 {
        LIVE_BYTES.fetch_add(n.wrapping_sub(l.size()), std::sync::atomic::Ordering::Relaxed);
        std::alloc::System.realloc(p, l, n)
    }
}

#[global_allocator]
static GLOBAL: CountingAlloc = CountingAlloc;

/// Give freed heap memory back to the OS. The VM frees a lot at once (garbage collection, code
/// eviction) and the Windows heap otherwise keeps those pages committed.
pub(crate) fn trim_memory() {
    #[cfg(windows)]
    {
        #[link(name = "kernel32")]
        extern "system" {
            fn GetProcessHeap() -> isize;
            fn HeapCompact(heap: isize, flags: u32) -> usize;
        }
        // SAFETY: plain FFI calls on the process heap.
        unsafe {
            HeapCompact(GetProcessHeap(), 0);
        }
    }
}

fn print_peak_memory() {
    if let Some((ws, private, _, _)) = peak_memory_kb() {
        eprintln!("[mem] peak working set {ws} KB, peak private {private} KB");
    }
}

fn open_jar(path: &std::path::Path) -> Result<Jar, String> {
    let name = path.display();
    let file = std::fs::File::open(path).map_err(|e| format!("{name}: {e}"))?;
    let len = file.metadata().map_err(|e| format!("{name}: {e}"))?.len();
    Jar::new(Box::new(FileStorage { file, len })).map_err(|e| format!("{name}: {e}"))
}

struct DirSource(PathBuf);

impl ClassSource for DirSource {
    fn read(&self, path: &str) -> Option<Vec<u8>> {
        let rel = path.trim_start_matches('/');
        if rel.split('/').any(|p| p == "..") {
            return None;
        }
        std::fs::read(self.0.join(rel)).ok()
    }
}

struct RcSource<T>(std::rc::Rc<T>);

impl<T: ClassSource> ClassSource for RcSource<T> {
    fn read(&self, path: &str) -> Option<Vec<u8>> {
        self.0.read(path)
    }
}

pub(crate) fn print_console(stream: ConsoleStream, text: &str) {
    use std::io::Write;
    match stream {
        ConsoleStream::Out => {
            let _ = std::io::stdout().write_all(text.as_bytes());
        }
        ConsoleStream::Err => {
            let _ = std::io::stderr().write_all(text.as_bytes());
        }
    }
}

struct ConsoleHost;

impl Host for ConsoleHost {
    fn console(&mut self, stream: ConsoleStream, text: &str) {
        print_console(stream, text);
    }
}

fn open_classpath(spec: &str) -> Result<ClassPath, String> {
    let mut sources: Vec<Box<dyn ClassSource>> = Vec::new();
    for part in spec.split(';').filter(|p| !p.is_empty()) {
        let p = PathBuf::from(part);
        if p.is_dir() {
            sources.push(Box::new(DirSource(p)));
        } else {
            sources.push(Box::new(open_jar(&p)?));
        }
    }
    Ok(ClassPath(sources))
}

fn usage() -> ! {
    eprintln!(
        "usage: j2me-emu [options] <game.jar>
options: --size WxH        screen size (default 240x320)
         --scale N         window zoom (default: largest that fits)
         --midlet <class>  MIDlet class (default: MIDlet-1 of the manifest)
         --shot out.png    run headless and save the last frame
           --ms N          virtual milliseconds to run (default 5000)
           --every N       also save a frame every N ms (out_001.png ...)
           --tap x,y@ms    tap the screen at a virtual time (repeatable)
           --key code@ms   press a MIDP key code (repeatable)
           --type text@ms  type characters (repeatable)
           --real-saves    start from a copy of the window's saves (never written)
           --realtime      follow the wall clock (needed for network games)
       j2me-emu --main <ClassName> <classpath>
       j2me-emu --analyze <game.jar> [--missing]"
    );
    std::process::exit(2);
}

fn fail(msg: impl std::fmt::Display) -> ! {
    eprintln!("error: {msg}");
    std::process::exit(1)
}

fn epoch_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// `j2me-emu [options] game.jar`
fn run_midlet(args: &[String]) {
    let mut config = VmConfig {
        epoch_ms: epoch_ms(),
        profile: std::env::var_os("J2ME_PROFILE").is_some(),
        trace_exceptions: std::env::var_os("J2ME_TRACE").is_some(),
        gc_min_bytes: std::env::var("J2ME_GC_MIN_KB").ok().and_then(|v| v.parse::<usize>().ok()).map_or(1 << 20, |k| k << 10),
        gc_growth_div: std::env::var("J2ME_GC_DIV").ok().and_then(|v| v.parse().ok()).unwrap_or(8),
        code_evict_secs: if std::env::var_os("J2ME_NO_EVICT").is_some() { None } else { Some(30) },
        watch_fields: std::env::var("J2ME_WATCH")
            .map(|v| v.split(',').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect())
            .unwrap_or_default(),
        log_calls: std::env::var("J2ME_LOGCALL")
            .map(|v| v.split(',').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect())
            .unwrap_or_default(),
        ..VmConfig::default()
    };
    let (mut jar, mut midlet, mut shot, mut run_ms, mut every) = (None, None, None, 5000u64, 0u64);
    let mut scale = None;
    let mut real_saves = false;
    let mut realtime = false;
    let mut script = Vec::new();
    let mut it = args.iter();
    while let Some(a) = it.next() {
        let mut val = || it.next().cloned().unwrap_or_else(|| usage());
        match a.as_str() {
            "--size" => {
                let v = val();
                let (w, h) = v.split_once('x').unwrap_or_else(|| usage());
                config.screen_width = w.parse().unwrap_or_else(|_| usage());
                config.screen_height = h.parse().unwrap_or_else(|_| usage());
            }
            "--midlet" => midlet = Some(val()),
            "--real-saves" => real_saves = true,
            "--realtime" => realtime = true,
            "--scale" => scale = Some(val().parse().unwrap_or_else(|_| usage())),
            "--shot" => shot = Some(val()),
            "--ms" => run_ms = val().parse().unwrap_or_else(|_| usage()),
            "--every" => every = val().parse().unwrap_or_else(|_| usage()),
            "--tap" | "--key" | "--type" => {
                let v = val();
                let spec = match a.as_str() {
                    "--key" => format!("key:{v}"),
                    "--type" => format!("text:{v}"),
                    _ => v,
                };
                script.extend(shot::parse_script(&spec).unwrap_or_else(|e| fail(e)));
            }
            s if s.starts_with("--") => usage(),
            _ => jar = Some(a.clone()),
        }
    }
    if std::env::var_os("J2ME_DEBUG_TEXT").is_some() {
        config.properties.push(("j2me.debug.text".into(), "1".into()));
    }
    let jar_path = PathBuf::from(jar.unwrap_or_else(|| usage()));
    let jar = open_jar(&jar_path).unwrap_or_else(|e| fail(e));
    let has_midlet_entry =
        jar.read("META-INF/MANIFEST.MF").is_some_and(|m| String::from_utf8_lossy(&m).contains("MIDlet-1"));
    if midlet.is_none() && !has_midlet_entry {
        // No manifest entry: look for the MIDlet class.
        let mut names: Vec<String> = jar.names().filter(|n| n.ends_with(".class")).map(String::from).collect();
        names.sort();
        match j2me_core::find_midlets(&jar, &names).first() {
            Some(c) => {
                eprintln!("no MIDlet-1 in the manifest; starting {c}");
                midlet = Some(c.clone());
            }
            None => fail("no MIDlet class found in the jar"),
        }
    }
    let (sw, sh) = (config.screen_width, config.screen_height);
    let mut vm = Vm::new(Box::new(jar), config);
    let game = jar_path.file_stem().and_then(|s| s.to_str()).unwrap_or("game").to_string();
    let plat = if shot.is_some() && real_saves {
        platform::DesktopPlatform::snapshot(&game)
    } else if shot.is_some() {
        platform::DesktopPlatform::with_dir(None)
    } else {
        platform::DesktopPlatform::new(&game)
    };
    let mut plat = plat;
    // Headless runs are silent unless asked (J2ME_SOUND=1).
    plat.set_sound(shot.is_none() || std::env::var_os("J2ME_SOUND").is_some());
    let waker = plat.waker();
    vm.set_platform(Box::new(plat));
    if let Err(e) = vm.start_midlet(midlet.as_deref()) {
        fail(e);
    }
    match shot {
        Some(out) => {
            if let Err(e) = shot::run(&mut vm, run_ms, script, &out, every, realtime) {
                fail(e);
            }
            eprint!("{}", vm.profile_report());
            if std::env::var_os("J2ME_PROFILE").is_some() {
                eprintln!("[meta] {}", vm.metadata_report());
            }
            print_peak_memory();
        }
        None => {
            let name = vm
                .app_property("MIDlet-1")
                .and_then(|m| m.split(',').next().map(|s| s.trim().to_string()))
                .filter(|s| !s.is_empty())
                .unwrap_or(game);
            #[cfg(windows)]
            if let Err(e) = win::run(&mut vm, &name, sw, sh, scale, waker.0) {
                fail(e);
            }
            #[cfg(not(windows))]
            {
                let _ = (name, sw, sh, scale, waker);
                fail("the window is only implemented on Windows; use --shot");
            }
            if std::env::var_os("J2ME_STATS").is_some() {
                let st = vm.stats();
                eprintln!(
                    "[stats] {} insns, {} classes, {} objects, heap {} KB, {} GCs",
                    st.insns, st.classes, st.objects, st.heap_bytes / 1024, st.gc_count
                );
                print_peak_memory();
            }
        }
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.len() >= 2 && args[0] == "--analyze" {
        let jar = open_jar(std::path::Path::new(&args[1])).unwrap_or_else(|e| {
            eprintln!("error: {e}");
            std::process::exit(1)
        });
        let mut names: Vec<String> = jar.names().filter(|n| n.ends_with(".class")).map(String::from).collect();
        names.sort();
        // Link every class: reports hierarchy problems (missing superclasses/interfaces).
        let vm_jar = std::rc::Rc::new(jar);
        let mut vm = Vm::new(Box::new(RcSource(vm_jar.clone())), VmConfig::default());
        let mut failed = std::collections::BTreeMap::<String, Vec<String>>::new();
        for n in &names {
            let class = n.trim_end_matches(".class");
            if let Err(e) = vm.preload(class) {
                failed.entry(e.to_string()).or_default().push(class.to_string());
            }
        }
        for (err, classes) in failed {
            println!("LINK {err}: {} class(es), e.g. {}", classes.len(), classes[..classes.len().min(4)].join(", "));
        }
        let st = vm.stats();
        eprintln!("[stats] linked {} classes, heap {} KB", st.classes, st.heap_bytes / 1024);
        eprintln!("[meta] {}", vm.metadata_report());
        print_peak_memory();
        let report = j2me_core::analyze(&*vm_jar, &names);
        print!("{}", report.to_text(args.get(2).map(|s| s == "--missing").unwrap_or(false)));
        return;
    }
    if args.first().map(|a| a != "--main").unwrap_or(true) {
        run_midlet(&args);
        return;
    }
    if args.len() != 3 {
        usage();
    }
    let cp = match open_classpath(&args[2]) {
        Ok(cp) => cp,
        Err(e) => {
            eprintln!("error: {e}");
            std::process::exit(1);
        }
    };
    let mut vm = Vm::new(Box::new(cp), VmConfig { epoch_ms: epoch_ms(), ..VmConfig::default() });
    if let Err(e) = vm.start_main(&args[1]) {
        eprintln!("error: {e}");
        std::process::exit(1);
    }
    let start = Instant::now();
    let show_stats = std::env::var_os("J2ME_STATS").is_some();
    let mut host = ConsoleHost;
    loop {
        let now = start.elapsed().as_millis() as u64;
        match vm.run_until(now, &mut host) {
            Ok(Wake::Exited) => {
                if show_stats {
                    let st = vm.stats();
                    let ms = start.elapsed().as_millis().max(1);
                    eprintln!(
                        "[stats] {} ms, {} insns ({} M/s), {} classes, {} objects, heap {} KB, {} GCs",
                        ms,
                        st.insns,
                        st.insns as u128 / ms / 1000,
                        st.classes,
                        st.objects,
                        st.heap_bytes / 1024,
                        st.gc_count
                    );
                    print_peak_memory();
                }
                break;
            }
            Ok(Wake::At(t)) if t > now => std::thread::sleep(std::time::Duration::from_millis(t - now)),
            Ok(_) => {}
            Err(e) => {
                eprintln!("vm error: {e}");
                std::process::exit(1);
            }
        }
    }
}
