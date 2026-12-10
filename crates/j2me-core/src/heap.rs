//! Object heap: an arena indexed by `ObjId`, collected by a mark-sweep GC (see gc.rs).

use crate::class::ClassId;
use crate::value::{ObjId, Ref, Value};

/// Java string contents: Latin-1 (1 byte/char) when possible, UTF-16 otherwise.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum JStr {
    Latin1(Box<[u8]>),
    Utf16(Box<[u16]>),
}

impl JStr {
    pub fn from_units(units: &[u16]) -> JStr {
        if units.iter().all(|&u| u <= 0xFF) {
            JStr::Latin1(units.iter().map(|&u| u as u8).collect())
        } else {
            JStr::Utf16(units.into())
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

#[derive(Debug)]
pub enum ObjKind {
    /// Ordinary instance: field slots (superclass fields first).
    Fields(Box<[Value]>),
    Str(JStr),
    StrBuf(Vec<u16>),
    /// java.lang.Class object for a loaded class.
    ClassObj(ClassId),
    ArrI(Box<[i32]>),
    ArrJ(Box<[i64]>),
    ArrF(Box<[f32]>),
    ArrD(Box<[f64]>),
    /// byte[] and boolean[]
    ArrB(Box<[i8]>),
    ArrC(Box<[u16]>),
    ArrS(Box<[i16]>),
    ArrRef(Box<[Ref]>),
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
        ObjKind::Fields(f) => f.len() * std::mem::size_of::<Value>(),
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

    /// Push the references held by object `id` onto `out`.
    pub fn children(&self, id: ObjId, out: &mut Vec<ObjId>) {
        match &self.get(id).kind {
            ObjKind::Fields(f) => out.extend(f.iter().filter_map(|v| match v {
                Value::Ref(Some(r)) => Some(*r),
                _ => None,
            })),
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
