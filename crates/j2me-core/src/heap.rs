//! Object heap: an arena indexed by `ObjId`, collected by a mark-sweep GC (see gc.rs).

use crate::class::ClassId;
use crate::thin::Thin;
use crate::value::{ObjId, Ref, Value};

/// Java string contents: Latin-1 (1 byte/char) when possible, UTF-16 otherwise.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum JStr {
    Latin1(Thin<u8>),
    Utf16(Thin<u16>),
}

impl JStr {
    pub fn from_units(units: &[u16]) -> JStr {
        if units.iter().all(|&u| u <= 0xFF) {
            JStr::Latin1(units.iter().map(|&u| u as u8).collect())
        } else {
            JStr::Utf16(Thin::from_slice(units))
        }
    }
    pub fn from_str(s: &str) -> JStr {
        if s.chars().all(|c| (c as u32) <= 0xFF) {
            JStr::Latin1(s.chars().map(|c| c as u8).collect())
        } else {
            JStr::Utf16(s.encode_utf16().collect())
        }
    }
    pub fn len(&self) -> usize {
        match self {
            JStr::Latin1(b) => b.len(),
            JStr::Utf16(u) => u.len(),
        }
    }
    #[inline]
    pub fn at(&self, i: usize) -> u16 {
        match self {
            JStr::Latin1(b) => b[i] as u16,
            JStr::Utf16(u) => u[i],
        }
    }
    pub fn units(&self) -> Vec<u16> {
        match self {
            JStr::Latin1(b) => b.iter().map(|&c| c as u16).collect(),
            JStr::Utf16(u) => u.to_vec(),
        }
    }
    pub fn to_string_lossy(&self) -> String {
        match self {
            JStr::Latin1(b) => b.iter().map(|&c| c as char).collect(),
            JStr::Utf16(u) => String::from_utf16_lossy(u),
        }
    }
    pub fn java_hash(&self) -> i32 {
        let mut h: i32 = 0;
        for i in 0..self.len() {
            h = h.wrapping_mul(31).wrapping_add(self.at(i) as i32);
        }
        h
    }
}

/// Type of an instance field slot. Fields are stored as raw 32-bit words, like in a JVM:
/// long/double take two slots (low word first, then `Hi`), references are `ObjId::raw` or 0.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum FKind {
    Int,
    Float,
    Long,
    Double,
    Ref,
    /// Second word of a long/double.
    Hi,
}

impl FKind {
    pub fn of_desc(desc: &str) -> FKind {
        match desc.as_bytes().first() {
            Some(b'J') => FKind::Long,
            Some(b'D') => FKind::Double,
            Some(b'F') => FKind::Float,
            Some(b'L') | Some(b'[') => FKind::Ref,
            _ => FKind::Int,
        }
    }
    pub fn words(self) -> usize {
        match self {
            FKind::Long | FKind::Double => 2,
            _ => 1,
        }
    }
}

/// Read field `slot` of type `k`.
#[inline]
pub fn read_field(f: &[u32], slot: usize, k: FKind) -> Option<Value> {
    let w = *f.get(slot)?;
    Some(match k {
        FKind::Int | FKind::Hi => Value::Int(w as i32),
        FKind::Float => Value::Float(f32::from_bits(w)),
        FKind::Ref => Value::Ref(std::num::NonZeroU32::new(w).map(ObjId)),
        FKind::Long => Value::Long((((*f.get(slot + 1)? as u64) << 32) | w as u64) as i64),
        FKind::Double => Value::Double(f64::from_bits(((*f.get(slot + 1)? as u64) << 32) | w as u64)),
    })
}

/// Write `v` into field `slot` (the value's own type decides the layout). False if out of range.
#[inline]
pub fn write_field(f: &mut [u32], slot: usize, v: Value) -> bool {
    let (lo, hi) = match v {
        Value::Int(i) => (i as u32, None),
        Value::Float(x) => (x.to_bits(), None),
        Value::Ref(r) => (r.map_or(0, |o| o.raw()), None),
        Value::Long(l) => (l as u32, Some((l as u64 >> 32) as u32)),
        Value::Double(d) => (d.to_bits() as u32, Some((d.to_bits() >> 32) as u32)),
        Value::Top | Value::RetAddr(_) => (0, None),
    };
    let need = slot + 1 + hi.is_some() as usize;
    if need > f.len() {
        return false;
    }
    f[slot] = lo;
    if let Some(h) = hi {
        f[slot + 1] = h;
    }
    true
}

#[derive(Debug)]
pub enum ObjKind {
    /// Ordinary instance: field words (superclass fields first), typed by the class's
    /// `slot_kinds`.
    Fields(Thin<u32>),
    Str(JStr),
    /// Boxed: a Vec is 24 bytes and would make every object bigger.
    #[allow(clippy::box_collection)]
    StrBuf(Box<Vec<u16>>),
    /// java.lang.Class object for a loaded class.
    ClassObj(ClassId),
    ArrI(Thin<i32>),
    ArrJ(Thin<i64>),
    ArrF(Thin<f32>),
    ArrD(Thin<f64>),
    /// byte[] and boolean[]
    ArrB(Thin<i8>),
    ArrC(Thin<u16>),
    ArrS(Thin<i16>),
    ArrRef(Thin<Ref>),
}

#[derive(Debug)]
pub struct Obj {
    pub class: ClassId,
    /// Monitor: owner thread id in the high 16 bits, recursion count in the low 16. 0 = unlocked.
    pub lock: u32,
    pub kind: ObjKind,
}

#[derive(Default)]
pub struct Heap {
    objs: Vec<Option<Obj>>,
    free: Vec<u32>,
    /// Approximate bytes of live objects (recomputed exactly by each GC).
    pub bytes: usize,
}

pub fn kind_size(k: &ObjKind) -> usize {
    16 + match k {
        ObjKind::Fields(f) => f.len() * 4,
        ObjKind::Str(JStr::Latin1(b)) => b.len(),
        ObjKind::Str(JStr::Utf16(u)) => u.len() * 2,
        ObjKind::StrBuf(v) => v.capacity() * 2,
        ObjKind::ClassObj(_) => 0,
        ObjKind::ArrI(a) => a.len() * 4,
        ObjKind::ArrJ(a) => a.len() * 8,
        ObjKind::ArrF(a) => a.len() * 4,
        ObjKind::ArrD(a) => a.len() * 8,
        ObjKind::ArrB(a) => a.len(),
        ObjKind::ArrC(a) => a.len() * 2,
        ObjKind::ArrS(a) => a.len() * 2,
        ObjKind::ArrRef(a) => a.len() * 4,
    }
}

impl Heap {
    pub fn alloc(&mut self, class: ClassId, kind: ObjKind) -> ObjId {
        self.bytes += kind_size(&kind);
        let obj = Some(Obj { class, lock: 0, kind });
        if let Some(i) = self.free.pop() {
            self.objs[i as usize] = obj;
            ObjId::from_index(i as usize)
        } else {
            if self.objs.len() == self.objs.capacity() {
                // Grow by a quarter instead of doubling: the table is one of the biggest blocks.
                self.objs.reserve_exact((self.objs.len() / 4).max(1024));
            }
            self.objs.push(obj);
            ObjId::from_index(self.objs.len() - 1)
        }
    }

    #[inline]
    pub fn get(&self, id: ObjId) -> &Obj {
        // An ObjId is only ever created by alloc and objects are not freed while reachable.
        self.objs[id.index()].as_ref().expect("dangling ObjId")
    }

    #[inline]
    pub fn get_mut(&mut self, id: ObjId) -> &mut Obj {
        self.objs[id.index()].as_mut().expect("dangling ObjId")
    }

    pub fn count(&self) -> usize {
        self.objs.len() - self.free.len()
    }

    /// Bytes held by the slot arena itself (allocated capacity).
    pub fn arena_bytes(&self) -> usize {
        self.objs.capacity() * std::mem::size_of::<Option<Obj>>() + self.free.capacity() * 4
    }

    /// Number of slots (live or free); object indexes are below this.
    pub fn capacity(&self) -> usize {
        self.objs.len()
    }

    /// Every slot, in index order (save states).
    pub(crate) fn slots(&self) -> &[Option<Obj>] {
        &self.objs
    }

    /// Replace the whole heap with `objs` (save states): indexes are kept, so object ids stay valid.
    pub(crate) fn restore(&mut self, objs: Vec<Option<Obj>>) {
        self.bytes = objs.iter().flatten().map(|o| kind_size(&o.kind)).sum();
        self.free = (0..objs.len() as u32).rev().filter(|&i| objs[i as usize].is_none()).collect();
        self.objs = objs;
    }

    /// Push the references held by object `id` onto `out`. `ref_slots(class)` lists the
    /// reference fields of an instance.
    pub fn children<'a>(&self, id: ObjId, out: &mut Vec<ObjId>, ref_slots: impl Fn(ClassId) -> &'a [u16]) {
        let o = self.get(id);
        match &o.kind {
            ObjKind::Fields(f) => {
                for &s in ref_slots(o.class) {
                    if let Some(r) = f.get(s as usize).and_then(|&w| std::num::NonZeroU32::new(w)) {
                        out.push(ObjId(r));
                    }
                }
            }
            ObjKind::ArrRef(a) => out.extend(a.iter().flatten().copied()),
            _ => {}
        }
    }

    /// (kind, objects, bytes) of the current heap, for profiling.
    pub fn breakdown(&self) -> Vec<(&'static str, usize, usize)> {
        let names = ["fields", "string", "strbuf", "class", "int[]", "long[]", "float[]", "double[]", "byte[]", "char[]", "short[]", "ref[]"];
        let mut out: Vec<(&'static str, usize, usize)> = names.iter().map(|&n| (n, 0, 0)).collect();
        for o in self.objs.iter().flatten() {
            let i = match &o.kind {
                ObjKind::Fields(_) => 0,
                ObjKind::Str(_) => 1,
                ObjKind::StrBuf(_) => 2,
                ObjKind::ClassObj(_) => 3,
                ObjKind::ArrI(_) => 4,
                ObjKind::ArrJ(_) => 5,
                ObjKind::ArrF(_) => 6,
                ObjKind::ArrD(_) => 7,
                ObjKind::ArrB(_) => 8,
                ObjKind::ArrC(_) => 9,
                ObjKind::ArrS(_) => 10,
                ObjKind::ArrRef(_) => 11,
            };
            out[i].1 += 1;
            out[i].2 += kind_size(&o.kind);
        }
        out.retain(|r| r.1 > 0);
        out.sort_by_key(|r| std::cmp::Reverse(r.2));
        out
    }

    /// Free every object whose bit is clear in `marks`. Returns the number freed.
    pub fn sweep(&mut self, marks: &[u64]) -> usize {
        let mut freed = 0;
        let mut bytes = 0;
        for (i, slot) in self.objs.iter_mut().enumerate() {
            let Some(o) = slot else { continue };
            if marks[i / 64] & (1 << (i % 64)) != 0 {
                bytes += kind_size(&o.kind);
            } else {
                *slot = None;
                self.free.push(i as u32);
                freed += 1;
            }
        }
        // Trailing free slots can be dropped so the arena shrinks after a burst.
        while matches!(self.objs.last(), Some(None)) {
            self.objs.pop();
        }
        let len = self.objs.len() as u32;
        self.free.retain(|&i| i < len);
        // Reuse low indexes first: keeps the arena compact.
        self.free.sort_unstable_by(|a, b| b.cmp(a));
        if self.objs.capacity() > self.objs.len() * 2 + 1024 {
            self.objs.shrink_to(self.objs.len() + self.objs.len() / 4);
        }
        self.free.shrink_to_fit();
        self.bytes = bytes;
        freed
    }
}

#[cfg(test)]
mod size_tests {
    #[test]
    fn object_slot_is_24_bytes() {
        assert_eq!(std::mem::size_of::<super::ObjKind>(), 16);
        assert_eq!(std::mem::size_of::<Option<super::Obj>>(), 24);
    }
}
