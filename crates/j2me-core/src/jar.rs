//! Minimal jar (zip) reader. Only the central directory is kept in memory; entries are read and
//! inflated on demand from a [`Storage`] (a byte slice, or a file supplied by the host).

use std::collections::HashMap;

use crate::value::VmError;

/// Where class files and resources come from. The host supplies an implementation.
pub trait ClassSource {
    /// Read a file by its path inside the jar, e.g. `"com/foo/Main.class"` or `"/icon.png"` without the slash.
    fn read(&self, path: &str) -> Option<Vec<u8>>;
}

/// Random-access bytes of a jar. The desktop host implements it for a file, so a 30 MB jar
/// costs only its directory in RAM.
#[allow(clippy::len_without_is_empty)]
pub trait Storage {
    fn len(&self) -> u64;
    /// Fill `buf` from offset `off`; false if out of range or on an I/O error.
    fn read_at(&self, off: u64, buf: &mut [u8]) -> bool;
}

fn slice_read_at(d: &[u8], off: u64, buf: &mut [u8]) -> bool {
    let Ok(start) = usize::try_from(off) else { return false };
    match start.checked_add(buf.len()).and_then(|end| d.get(start..end)) {
        Some(src) => {
            buf.copy_from_slice(src);
            true
        }
        None => false,
    }
}

impl Storage for Box<[u8]> {
    fn len(&self) -> u64 {
        <[u8]>::len(self) as u64
    }
    fn read_at(&self, off: u64, buf: &mut [u8]) -> bool {
        slice_read_at(self, off, buf)
    }
}

impl Storage for &'static [u8] {
    fn len(&self) -> u64 {
        <[u8]>::len(self) as u64
    }
    fn read_at(&self, off: u64, buf: &mut [u8]) -> bool {
        slice_read_at(self, off, buf)
    }
}

#[derive(Debug, Clone, Copy)]
struct Entry {
    method: u16,
    comp_size: u32,
    size: u32,
    local_offset: u32,
}

pub struct Jar {
    data: Box<dyn Storage>,
    entries: HashMap<Box<str>, Entry>,
}

fn rd16(d: &[u8], p: usize) -> Option<u16> {
    Some(u16::from_le_bytes([*d.get(p)?, *d.get(p + 1)?]))
}
fn rd32(d: &[u8], p: usize) -> Option<u32> {
    Some(u32::from_le_bytes([*d.get(p)?, *d.get(p + 1)?, *d.get(p + 2)?, *d.get(p + 3)?]))
}

fn jerr(msg: &str) -> VmError {
    VmError::Jar(msg.to_string())
}

/// Largest entry we agree to inflate (guards against zip bombs).
const MAX_ENTRY: u32 = 64 << 20;

impl Jar {
    /// A jar held in memory.
    pub fn from_bytes(data: Vec<u8>) -> Result<Jar, VmError> {
        Jar::new(Box::new(data.into_boxed_slice()))
    }

    pub fn new(data: Box<dyn Storage>) -> Result<Jar, VmError> {
        let len = data.len();
        // The End Of Central Directory record is in the last 22 + 65535 (comment) bytes.
        let tail_len = len.min(22 + 65535) as usize;
        let tail_start = len - tail_len as u64;
        let mut tail = vec![0u8; tail_len];
        if !data.read_at(tail_start, &mut tail) {
            return Err(jerr("cannot read the end of the jar"));
        }
        let eocd = (0..tail_len.saturating_sub(21))
            .rev()
            .find(|&p| rd32(&tail, p) == Some(0x0605_4b50))
            .ok_or_else(|| jerr("no end of central directory"))?;
        let count = rd16(&tail, eocd + 10).ok_or_else(|| jerr("truncated EOCD"))? as usize;
        let cd_size = rd32(&tail, eocd + 12).ok_or_else(|| jerr("truncated EOCD"))? as usize;
        let cd_off = rd32(&tail, eocd + 16).ok_or_else(|| jerr("truncated EOCD"))? as u64;
        if cd_off + cd_size as u64 > len {
            return Err(jerr("central directory out of range"));
        }
        let mut cd = vec![0u8; cd_size];
        if !data.read_at(cd_off, &mut cd) {
            return Err(jerr("cannot read the central directory"));
        }

        let mut entries = HashMap::with_capacity(count);
        let mut cp = 0usize;
        for _ in 0..count {
            if rd32(&cd, cp) != Some(0x0201_4b50) {
                return Err(jerr("bad central directory entry"));
            }
            let get = |o| rd16(&cd, cp + o).ok_or_else(|| jerr("truncated entry"));
            let get32 = |o| rd32(&cd, cp + o).ok_or_else(|| jerr("truncated entry"));
            let method = get(10)?;
            let comp_size = get32(20)?;
            let size = get32(24)?;
            let name_len = get(28)? as usize;
            let extra_len = get(30)? as usize;
            let comment_len = get(32)? as usize;
            let local_offset = get32(42)?;
            let name = cd.get(cp + 46..cp + 46 + name_len).ok_or_else(|| jerr("truncated name"))?;
            let name = String::from_utf8_lossy(name);
            if !name.ends_with('/') {
                entries.insert(name.into(), Entry { method, comp_size, size, local_offset });
            }
            cp += 46 + name_len + extra_len + comment_len;
        }
        entries.shrink_to_fit();
        Ok(Jar { data, entries })
    }

    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.entries.keys().map(|k| &**k)
    }

    fn read_entry(&self, e: &Entry) -> Option<Vec<u8>> {
        if e.size > MAX_ENTRY || e.comp_size > MAX_ENTRY {
            return None;
        }
        let lo = e.local_offset as u64;
        let mut hdr = [0u8; 30];
        if !self.data.read_at(lo, &mut hdr) || rd32(&hdr, 0)? != 0x0403_4b50 {
            return None;
        }
        let name_len = rd16(&hdr, 26)? as u64;
        let extra_len = rd16(&hdr, 28)? as u64;
        let mut raw = vec![0u8; e.comp_size as usize];
        if !self.data.read_at(lo + 30 + name_len + extra_len, &mut raw) {
            return None;
        }
        match e.method {
            0 => Some(raw),
            8 => {
                let mut out = miniz_oxide::inflate::decompress_to_vec_with_limit(&raw, e.size as usize).ok()?;
                out.shrink_to_fit();
                Some(out)
            }
            _ => None,
        }
    }
}

impl ClassSource for Jar {
    fn read(&self, path: &str) -> Option<Vec<u8>> {
        let path = path.trim_start_matches('/');
        let e = self.entries.get(path)?;
        self.read_entry(e)
    }
}

/// Several sources searched in order.
pub struct ClassPath(pub Vec<Box<dyn ClassSource>>);

impl ClassSource for ClassPath {
    fn read(&self, path: &str) -> Option<Vec<u8>> {
        self.0.iter().find_map(|s| s.read(path))
    }
}
