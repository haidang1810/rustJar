//! Save states: the whole VM as bytes, and back.
//!
//! What is written: the classes in load order (by name, so loading them again gives the same
//! class ids) with their static values and initialization states, every heap slot (so object ids
//! stay valid), the threads (values, frames as method + pc), the virtual clock, the event queue,
//! the last frame, the loaded sounds and the record stores. Decoded code and constant
//! resolutions are not written: both are rebuilt from the jar on demand (decoding is
//! deterministic, so saved program counters stay valid).
//!
//! A save state only makes sense for the same jar: the MIDlet name and version and the list of
//! classes must match. Network connections cannot be saved; threads waiting on a socket see it
//! closed.

use std::sync::Arc;

use crate::audio::{Midi, MidiEvent, Pcm, Sound};
use crate::class::{ClassId, InitState, MethodId};
use crate::heap::{JStr, Obj, ObjKind};
use crate::interp::{Frame, Thread};
use crate::sched::TState;
use crate::thin::Thin;
use crate::value::{ObjId, Ref, Value, VmError};
use crate::Vm;

const MAGIC: &[u8; 4] = b"J2MS";
const VERSION: u32 = 1;

// ---------------------------------------------------------------- encoding

#[derive(Default)]
struct W(Vec<u8>);

impl W {
    fn u8(&mut self, v: u8) {
        self.0.push(v);
    }
    fn u16(&mut self, v: u16) {
        self.0.extend_from_slice(&v.to_le_bytes());
    }
    fn u32(&mut self, v: u32) {
        self.0.extend_from_slice(&v.to_le_bytes());
    }
    fn u64(&mut self, v: u64) {
        self.0.extend_from_slice(&v.to_le_bytes());
    }
    fn len(&mut self, n: usize) {
        self.u32(n as u32);
    }
    fn bytes(&mut self, b: &[u8]) {
        self.len(b.len());
        self.0.extend_from_slice(b);
    }
    fn str(&mut self, s: &str) {
        self.bytes(s.as_bytes());
    }
    fn obj(&mut self, r: Ref) {
        self.u32(r.map_or(0, |o| o.raw()));
    }
    fn value(&mut self, v: Value) {
        match v {
            Value::Top => self.u8(0),
            Value::Int(i) => {
                self.u8(1);
                self.u32(i as u32);
            }
            Value::Long(l) => {
                self.u8(2);
                self.u64(l as u64);
            }
            Value::Float(f) => {
                self.u8(3);
                self.u32(f.to_bits());
            }
            Value::Double(d) => {
                self.u8(4);
                self.u64(d.to_bits());
            }
            Value::Ref(r) => {
                self.u8(5);
                self.obj(r);
            }
            Value::RetAddr(a) => {
                self.u8(6);
                self.u32(a);
            }
        }
    }
    fn values(&mut self, vs: &[Value]) {
        self.len(vs.len());
        for &v in vs {
            self.value(v);
        }
    }
    /// A slice of plain numbers, as raw little-endian bytes.
    fn nums<T: Copy, const N: usize>(&mut self, xs: &[T], to: impl Fn(T) -> [u8; N]) {
        self.len(xs.len());
        self.0.reserve(xs.len() * N);
        for &x in xs {
            self.0.extend_from_slice(&to(x));
        }
    }
}

struct R<'a> {
    d: &'a [u8],
    p: usize,
}

fn bad() -> VmError {
    VmError::Unsupported("save state file is damaged or from another version".into())
}

impl<'a> R<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8], VmError> {
        let s = self.d.get(self.p..self.p.checked_add(n).ok_or_else(bad)?).ok_or_else(bad)?;
        self.p += n;
        Ok(s)
    }
    fn u8(&mut self) -> Result<u8, VmError> {
        Ok(self.take(1)?[0])
    }
    fn u16(&mut self) -> Result<u16, VmError> {
        Ok(u16::from_le_bytes(self.take(2)?.try_into().unwrap()))
    }
    fn u32(&mut self) -> Result<u32, VmError> {
        Ok(u32::from_le_bytes(self.take(4)?.try_into().unwrap()))
    }
    fn u64(&mut self) -> Result<u64, VmError> {
        Ok(u64::from_le_bytes(self.take(8)?.try_into().unwrap()))
    }
    fn len(&mut self) -> Result<usize, VmError> {
        let n = self.u32()? as usize;
        // No length can exceed what is left of the file (every element takes at least a byte).
        if n > self.d.len() - self.p {
            return Err(bad());
        }
        Ok(n)
    }
    fn bytes(&mut self) -> Result<&'a [u8], VmError> {
        let n = self.len()?;
        self.take(n)
    }
    fn str(&mut self) -> Result<String, VmError> {
        String::from_utf8(self.bytes()?.to_vec()).map_err(|_| bad())
    }
    fn obj(&mut self) -> Result<Ref, VmError> {
        Ok(std::num::NonZeroU32::new(self.u32()?).map(ObjId))
    }
    fn value(&mut self) -> Result<Value, VmError> {
        Ok(match self.u8()? {
            0 => Value::Top,
            1 => Value::Int(self.u32()? as i32),
            2 => Value::Long(self.u64()? as i64),
            3 => Value::Float(f32::from_bits(self.u32()?)),
            4 => Value::Double(f64::from_bits(self.u64()?)),
            5 => Value::Ref(self.obj()?),
            6 => Value::RetAddr(self.u32()?),
            _ => return Err(bad()),
        })
    }
    fn values(&mut self) -> Result<Vec<Value>, VmError> {
        let n = self.len()?;
        (0..n).map(|_| self.value()).collect()
    }
    fn nums<T, const N: usize>(&mut self, from: impl Fn([u8; N]) -> T) -> Result<Vec<T>, VmError> {
        let n = self.u32()? as usize;
        let raw = self.take(n.checked_mul(N).ok_or_else(bad)?)?;
        Ok(raw.as_chunks::<N>().0.iter().map(|&c| from(c)).collect())
    }
}

// ---------------------------------------------------------------- pieces

fn write_kind(w: &mut W, k: &ObjKind) {
    match k {
        ObjKind::Fields(f) => {
            w.u8(0);
            w.nums(f, u32::to_le_bytes);
        }
        ObjKind::Str(JStr::Latin1(b)) => {
            w.u8(1);
            w.bytes(b);
        }
        ObjKind::Str(JStr::Utf16(u)) => {
            w.u8(2);
            w.nums(u, u16::to_le_bytes);
        }
        ObjKind::StrBuf(v) => {
            w.u8(3);
            w.nums(v, u16::to_le_bytes);
        }
        ObjKind::ClassObj(c) => {
            w.u8(4);
            w.u32(c.0);
        }
        ObjKind::ArrI(a) => {
            w.u8(5);
            w.nums(a, i32::to_le_bytes);
        }
        ObjKind::ArrJ(a) => {
            w.u8(6);
            w.nums(a, i64::to_le_bytes);
        }
        ObjKind::ArrF(a) => {
            w.u8(7);
            w.nums(a, f32::to_le_bytes);
        }
        ObjKind::ArrD(a) => {
            w.u8(8);
            w.nums(a, f64::to_le_bytes);
        }
        ObjKind::ArrB(a) => {
            w.u8(9);
            w.nums(a, i8::to_le_bytes);
        }
        ObjKind::ArrC(a) => {
            w.u8(10);
            w.nums(a, u16::to_le_bytes);
        }
        ObjKind::ArrS(a) => {
            w.u8(11);
            w.nums(a, i16::to_le_bytes);
        }
        ObjKind::ArrRef(a) => {
            w.u8(12);
            w.nums(a, |r: Ref| r.map_or(0, |o| o.raw()).to_le_bytes());
        }
    }
}

fn read_kind(r: &mut R) -> Result<ObjKind, VmError> {
    Ok(match r.u8()? {
        0 => ObjKind::Fields(Thin::from_slice(&r.nums(u32::from_le_bytes)?)),
        1 => ObjKind::Str(JStr::Latin1(Thin::from_slice(r.bytes()?))),
        2 => ObjKind::Str(JStr::Utf16(Thin::from_slice(&r.nums(u16::from_le_bytes)?))),
        3 => ObjKind::StrBuf(Box::new(r.nums(u16::from_le_bytes)?)),
        4 => ObjKind::ClassObj(ClassId(r.u32()?)),
        5 => ObjKind::ArrI(Thin::from_slice(&r.nums(i32::from_le_bytes)?)),
        6 => ObjKind::ArrJ(Thin::from_slice(&r.nums(i64::from_le_bytes)?)),
        7 => ObjKind::ArrF(Thin::from_slice(&r.nums(f32::from_le_bytes)?)),
        8 => ObjKind::ArrD(Thin::from_slice(&r.nums(f64::from_le_bytes)?)),
        9 => ObjKind::ArrB(Thin::from_slice(&r.nums(i8::from_le_bytes)?)),
        10 => ObjKind::ArrC(Thin::from_slice(&r.nums(u16::from_le_bytes)?)),
        11 => ObjKind::ArrS(Thin::from_slice(&r.nums(i16::from_le_bytes)?)),
        12 => ObjKind::ArrRef(Thin::from_slice(&r.nums(|b: [u8; 4]| std::num::NonZeroU32::new(u32::from_le_bytes(b)).map(ObjId))?)),
        _ => return Err(bad()),
    })
}

fn write_state(w: &mut W, s: &TState) {
    match *s {
        TState::Runnable => w.u8(0),
        TState::Sleeping { until } => {
            w.u8(1);
            w.u64(until);
        }
        TState::Waiting { obj, until, count } => {
            w.u8(2);
            w.obj(Some(obj));
            w.u64(until);
            w.u32(count);
        }
        TState::Blocked { obj, count } => {
            w.u8(3);
            w.obj(Some(obj));
            w.u32(count);
        }
        TState::Joining { target, until } => {
            w.u8(4);
            w.obj(Some(target));
            w.u64(until);
        }
        TState::WaitEvent => w.u8(5),
        // Sockets do not survive a save: the thread wakes up and finds its connection closed.
        TState::WaitIo { .. } => w.u8(0),
    }
}

fn read_state(r: &mut R) -> Result<TState, VmError> {
    let obj = |r: &mut R| r.obj()?.ok_or_else(bad);
    Ok(match r.u8()? {
        0 => TState::Runnable,
        1 => TState::Sleeping { until: r.u64()? },
        2 => TState::Waiting { obj: obj(r)?, until: r.u64()?, count: r.u32()? },
        3 => TState::Blocked { obj: obj(r)?, count: r.u32()? },
        4 => TState::Joining { target: obj(r)?, until: r.u64()? },
        5 => TState::WaitEvent,
        _ => return Err(bad()),
    })
}

fn write_sound(w: &mut W, s: &Sound) {
    match s {
        Sound::Pcm(p) => {
            w.u8(0);
            w.u32(p.rate);
            w.u16(p.channels);
            w.nums(&p.samples, i16::to_le_bytes);
        }
        Sound::Midi(m) => {
            w.u8(1);
            w.u64(m.duration_us);
            w.len(m.events.len());
            for e in &m.events {
                w.u64(e.time_us);
                w.0.extend_from_slice(&e.msg);
            }
        }
    }
}

fn read_sound(r: &mut R) -> Result<Sound, VmError> {
    Ok(match r.u8()? {
        0 => {
            let (rate, channels) = (r.u32()?, r.u16()?);
            Sound::Pcm(Arc::new(Pcm { rate, channels, samples: r.nums(i16::from_le_bytes)?.into() }))
        }
        1 => {
            let duration_us = r.u64()?;
            let n = r.len()?;
            let mut events = Vec::with_capacity(n);
            for _ in 0..n {
                let time_us = r.u64()?;
                let m = r.take(3)?;
                events.push(MidiEvent { time_us, msg: [m[0], m[1], m[2]] });
            }
            Sound::Midi(Arc::new(Midi { events, duration_us }))
        }
        _ => return Err(bad()),
    })
}

/// Identifies the game a save state belongs to.
fn game_id(vm: &mut Vm) -> String {
    let get = |vm: &mut Vm, k: &str| vm.app_property(k).unwrap_or_default();
    format!("{}|{}|{}", get(vm, "MIDlet-Name"), get(vm, "MIDlet-Vendor"), get(vm, "MIDlet-Version"))
}

// ---------------------------------------------------------------- the VM

/// Everything read from a save state, checked before the running VM is touched.
struct Loaded {
    now_ms: u64,
    counters: [u64; 8],
    classes: Vec<(String, InitState, Vec<Value>, Ref)>,
    pending_string_consts: Vec<(ClassId, u16, u16)>,
    objs: Vec<Option<Obj>>,
    interned: Vec<ObjId>,
    threads: Vec<Thread>,
    events: Vec<[i32; 3]>,
    frame: Vec<u32>,
    sounds: Vec<(i32, Sound)>,
    stores: Vec<(String, Vec<u8>)>,
}

impl Vm {
    /// Phone screen size given to the MIDlet.
    pub fn screen_size(&self) -> (u32, u32) {
        (self.config.screen_width, self.config.screen_height)
    }

    /// Names of the record stores (through the platform).
    pub fn rms_names(&mut self) -> Vec<String> {
        self.platform.rms_list()
    }

    /// A record store file's bytes.
    pub fn rms_read(&mut self, name: &str) -> Option<Vec<u8>> {
        self.platform.rms_load(name)
    }

    /// Replace (or with None delete) a record store file.
    pub fn rms_write(&mut self, name: &str, data: Option<&[u8]>) {
        self.platform.rms_save(name, data)
    }

    /// The virtual clock (ms since the MIDlet started, across save states).
    pub fn now_ms(&self) -> u64 {
        self.now_ms
    }

    /// Set the wall-clock time (ms since 1970) of virtual time 0, for System.currentTimeMillis.
    pub fn set_epoch_ms(&mut self, epoch_ms: u64) {
        self.config.epoch_ms = epoch_ms;
    }

    /// Write the whole VM state. Call between `run_until` calls.
    pub fn save_state(&mut self) -> Result<Vec<u8>, VmError> {
        if self.nest != 0 {
            return Err(VmError::Unsupported("cannot save inside a native call".into()));
        }
        let mut w = W::default();
        w.0.extend_from_slice(MAGIC);
        w.u32(VERSION);
        let id = game_id(self);
        w.str(&id);
        w.u32(self.config.screen_width);
        w.u32(self.config.screen_height);
        w.u64(self.now_ms);
        for v in [
            self.next_tid as u64,
            self.rr as u64,
            self.gc_count as u64,
            self.insn_count,
            self.next_sound as u64,
            self.exited as u64,
            self.code_clock as u64,
            self.next_evict as u64,
        ] {
            w.u64(v);
        }

        w.len(self.classes.len());
        for c in &self.classes {
            w.str(&c.name);
            match c.init {
                InitState::NotInit => w.u8(0),
                InitState::InProgress(t) => {
                    w.u8(1);
                    w.u32(t);
                }
                InitState::Done => w.u8(2),
                InitState::Failed => w.u8(3),
            }
            w.values(&c.statics);
            w.obj(c.class_obj);
        }
        w.len(self.pending_string_consts.len());
        for &(c, slot, cv) in &self.pending_string_consts {
            w.u32(c.0);
            w.u16(slot);
            w.u16(cv);
        }

        let slots = self.heap.slots();
        w.len(slots.len());
        for s in slots {
            match s {
                None => w.u8(0),
                Some(o) => {
                    w.u8(1);
                    w.u32(o.class.0);
                    w.u32(o.lock);
                    write_kind(&mut w, &o.kind);
                }
            }
        }
        w.len(self.interned.len());
        for &o in self.interned.values() {
            w.obj(Some(o));
        }

        w.len(self.threads.len());
        for t in &self.threads {
            w.u32(t.id);
            w.obj(t.obj);
            write_state(&mut w, &t.state);
            w.u8(t.interrupted as u8);
            w.obj(t.pending);
            w.values(&t.values);
            w.len(t.frames.len());
            for f in &t.frames {
                w.u32(f.method.class.0);
                w.u16(f.method.index);
                w.u32(f.pc);
                w.u32(f.base);
                w.u32(f.sp_base);
                w.u8(f.is_clinit as u8);
                w.obj(f.sync);
            }
        }

        w.len(self.events.len());
        for e in &self.events {
            for &x in e {
                w.u32(x as u32);
            }
        }
        w.nums(&self.frame, u32::to_le_bytes);
        let mut sounds: Vec<_> = self.sounds.iter().collect();
        sounds.sort_by_key(|s| *s.0);
        w.len(sounds.len());
        for (&id, s) in sounds {
            w.u32(id as u32);
            write_sound(&mut w, s);
        }
        // The record stores as they are now, so the game's own saves match the restored state.
        let names = self.platform.rms_list();
        w.len(names.len());
        for n in names {
            let data = self.platform.rms_load(&n).unwrap_or_default();
            w.str(&n);
            w.bytes(&data);
        }
        Ok(w.0)
    }

    /// Replace the VM state with a saved one (same jar). On error before anything changed the
    /// VM is untouched; an error while reloading classes leaves it unusable.
    pub fn load_state(&mut self, data: &[u8]) -> Result<(), VmError> {
        let l = self.parse_state(data)?;
        // Classes: start over and load them in the saved order, which gives the same ids.
        self.classes.clear();
        self.class_by_name.clear();
        self.loading.clear();
        self.code_cache = None;
        self.string_class_id = None;
        self.prim_array_classes = [None; 9];
        for (i, (name, ..)) in l.classes.iter().enumerate() {
            let c = self.load_class(name)?;
            if c.0 as usize != i {
                return Err(VmError::Unsupported(format!("class {name} loaded out of order")));
            }
        }
        for (i, (_, init, statics, class_obj)) in l.classes.into_iter().enumerate() {
            let c = &mut self.classes[i];
            if c.statics.len() != statics.len() {
                return Err(VmError::Unsupported(format!("class {} changed", c.name)));
            }
            c.init = init;
            c.statics = statics;
            c.class_obj = class_obj;
        }
        self.pending_string_consts = l.pending_string_consts;
        self.heap.restore(l.objs);
        self.interned.clear();
        for o in l.interned {
            if let ObjKind::Str(s) = &self.heap.get(o).kind {
                let s = s.clone();
                self.interned.insert(s, o);
            }
        }
        // Frames run decoded code: decode the methods again (same program counters).
        let mut threads = l.threads;
        for t in threads.iter_mut() {
            for f in t.frames.iter_mut() {
                f.code = match self.method_code(f.method) {
                    Ok(c) => c,
                    Err(_) => return Err(VmError::Unsupported("method of a saved frame is gone".into())),
                };
            }
        }
        self.threads = threads;
        self.now_ms = l.now_ms;
        let [next_tid, rr, gc_count, insns, next_sound, exited, code_clock, next_evict] = l.counters;
        self.next_tid = next_tid as u32;
        self.rr = rr as usize;
        self.gc_count = gc_count as u32;
        self.insn_count = insns;
        self.next_sound = next_sound as i32;
        self.exited = exited != 0;
        self.code_clock = code_clock as u32;
        self.next_evict = next_evict as u32;
        self.gc_requested = false;
        self.gc_live = self.heap.bytes;
        self.gc_next = self.config.gc_min_bytes.max(self.heap.bytes + self.heap.bytes / self.config.gc_growth_div.max(1));
        self.events = l.events.into();
        // Found again at the next flush (object ids of the old heap mean nothing now).
        self.screen_obj = None;
        self.last_paint_ms = None;
        self.frame_ready = !l.frame.is_empty();
        self.frame = l.frame;
        self.out_buf.clear();
        self.err_buf.clear();
        // Sounds: the host forgets the current ones and gets the saved ones.
        for &id in self.sounds.keys() {
            self.platform.audio_close(id);
        }
        self.sounds.clear();
        for (id, s) in l.sounds {
            self.platform.audio_load(id, s.clone());
            self.sounds.insert(id, s);
        }
        for n in self.platform.rms_list() {
            if !l.stores.iter().any(|(s, _)| *s == n) {
                self.platform.rms_save(&n, None);
            }
        }
        for (n, d) in &l.stores {
            self.platform.rms_save(n, Some(d));
        }
        Ok(())
    }

    fn parse_state(&mut self, data: &[u8]) -> Result<Loaded, VmError> {
        let mut r = R { d: data, p: 0 };
        if r.take(4)? != MAGIC || r.u32()? != VERSION {
            return Err(VmError::Unsupported("not a save state of this emulator version".into()));
        }
        let id = r.str()?;
        if id != game_id(self) {
            return Err(VmError::Unsupported(format!("the save state is from another game ({})", id.replace('|', " "))));
        }
        let (w, h) = (r.u32()?, r.u32()?);
        if (w, h) != (self.config.screen_width, self.config.screen_height) {
            return Err(VmError::Unsupported(format!("the save state is for a {w}x{h} screen")));
        }
        let now_ms = r.u64()?;
        let mut counters = [0u64; 8];
        for c in counters.iter_mut() {
            *c = r.u64()?;
        }
        let n = r.len()?;
        let mut classes = Vec::with_capacity(n);
        for _ in 0..n {
            let name = r.str()?;
            let init = match r.u8()? {
                0 => InitState::NotInit,
                1 => InitState::InProgress(r.u32()?),
                2 => InitState::Done,
                3 => InitState::Failed,
                _ => return Err(bad()),
            };
            classes.push((name, init, r.values()?, r.obj()?));
        }
        let n = r.len()?;
        let mut pending_string_consts = Vec::with_capacity(n);
        for _ in 0..n {
            pending_string_consts.push((ClassId(r.u32()?), r.u16()?, r.u16()?));
        }
        let n = r.len()?;
        let mut objs = Vec::with_capacity(n);
        for _ in 0..n {
            objs.push(match r.u8()? {
                0 => None,
                1 => {
                    let class = ClassId(r.u32()?);
                    if class.0 as usize >= classes.len() {
                        return Err(bad());
                    }
                    Some(Obj { class, lock: r.u32()?, kind: read_kind(&mut r)? })
                }
                _ => return Err(bad()),
            });
        }
        let live = |o: Ref| o.is_none_or(|o| objs.get(o.index()).is_some_and(|s| s.is_some()));
        let n = r.len()?;
        let mut interned = Vec::with_capacity(n);
        for _ in 0..n {
            let o = r.obj()?.ok_or_else(bad)?;
            if !live(Some(o)) {
                return Err(bad());
            }
            interned.push(o);
        }
        let n = r.len()?;
        let mut threads = Vec::with_capacity(n);
        for _ in 0..n {
            let mut t = Thread::new(r.u32()?, r.obj()?);
            t.state = read_state(&mut r)?;
            t.interrupted = r.u8()? != 0;
            t.pending = r.obj()?;
            t.values = r.values()?;
            let nf = r.len()?;
            for _ in 0..nf {
                let class = ClassId(r.u32()?);
                let index = r.u16()?;
                if class.0 as usize >= classes.len() {
                    return Err(bad());
                }
                let (pc, base, sp_base) = (r.u32()?, r.u32()?, r.u32()?);
                let is_clinit = r.u8()? != 0;
                let sync = r.obj()?;
                if base > sp_base || sp_base as usize > t.values.len() || !live(sync) {
                    return Err(bad());
                }
                // The code is filled in once the classes are loaded again.
                t.frames.push(Frame { method: MethodId { class, index }, code: crate::decode::placeholder(), pc, base, sp_base, is_clinit, sync });
            }
            if !t.values.iter().all(|v| match v {
                Value::Ref(o) => live(*o),
                _ => true,
            }) {
                return Err(bad());
            }
            threads.push(t);
        }
        let n = r.len()?;
        let mut events = Vec::with_capacity(n);
        for _ in 0..n {
            events.push([r.u32()? as i32, r.u32()? as i32, r.u32()? as i32]);
        }
        let frame = r.nums(u32::from_le_bytes)?;
        let n = r.len()?;
        let mut sounds = Vec::with_capacity(n);
        for _ in 0..n {
            sounds.push((r.u32()? as i32, read_sound(&mut r)?));
        }
        let n = r.len()?;
        let mut stores = Vec::with_capacity(n);
        for _ in 0..n {
            stores.push((r.str()?, r.bytes()?.to_vec()));
        }
        if r.p != data.len() {
            return Err(bad());
        }
        Ok(Loaded { now_ms, counters, classes, pending_string_consts, objs, interned, threads, events, frame, sounds, stores })
    }
}
