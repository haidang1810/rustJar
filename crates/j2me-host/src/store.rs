//! Record stores as files: one `<name>.rms` per store in a directory per game.

use std::path::{Path, PathBuf};

use j2me_core::{MemPlatform, Platform};

pub struct RmsStore {
    /// None keeps the stores in memory.
    dir: Option<PathBuf>,
    mem: MemPlatform,
}

impl RmsStore {
    pub fn in_memory() -> RmsStore {
        RmsStore { dir: None, mem: MemPlatform::default() }
    }

    pub fn in_dir(dir: PathBuf) -> RmsStore {
        RmsStore { dir: Some(dir), mem: MemPlatform::default() }
    }

    /// The default save directory of `game`: `%LOCALAPPDATA%\j2me-emu\rms\<game>` on Windows,
    /// `$XDG_DATA_HOME/j2me-emu/rms/<game>` (or `~/.local/share/...`) elsewhere.
    pub fn default_dir(game: &str) -> PathBuf {
        let base = if cfg!(windows) {
            std::env::var_os("LOCALAPPDATA").map(PathBuf::from)
        } else {
            std::env::var_os("XDG_DATA_HOME")
                .map(PathBuf::from)
                .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local").join("share")))
        };
        base.unwrap_or_else(|| PathBuf::from(".")).join("j2me-emu").join("rms").join(encode_name(game))
    }

    /// In memory, starting as a copy of the stores in `dir` (which is never written).
    pub fn snapshot(dir: &Path) -> RmsStore {
        let mut s = RmsStore::in_memory();
        if let Ok(rd) = std::fs::read_dir(dir) {
            for e in rd.filter_map(|e| e.ok()) {
                let file = e.file_name();
                let Some(name) = file.to_str().and_then(|f| f.strip_suffix(".rms")).and_then(decode_name) else {
                    continue;
                };
                if let Ok(data) = std::fs::read(e.path()) {
                    s.mem.stores.insert(name, data);
                }
            }
        }
        s
    }

    fn path(dir: &Path, name: &str) -> PathBuf {
        dir.join(format!("{}.rms", encode_name(name)))
    }

    pub fn load(&mut self, name: &str) -> Option<Vec<u8>> {
        match &self.dir {
            Some(dir) => std::fs::read(Self::path(dir, name)).ok(),
            None => self.mem.rms_load(name),
        }
    }

    pub fn save(&mut self, name: &str, data: Option<&[u8]>) {
        let Some(dir) = &self.dir else { return self.mem.rms_save(name, data) };
        let path = Self::path(dir, name);
        let r = match data {
            Some(d) => std::fs::create_dir_all(dir).and_then(|_| {
                // Write a temporary file first so a crash never leaves a half-written store.
                let tmp = path.with_extension("tmp");
                std::fs::write(&tmp, d)?;
                std::fs::rename(&tmp, &path)
            }),
            None => std::fs::remove_file(&path).or(Ok(())),
        };
        if let Err(e) = r {
            eprintln!("record store {name}: {e}");
        }
    }

    pub fn list(&mut self) -> Vec<String> {
        let Some(dir) = &self.dir else { return self.mem.rms_list() };
        let Ok(rd) = std::fs::read_dir(dir) else { return Vec::new() };
        rd.filter_map(|e| e.ok())
            .filter_map(|e| e.file_name().to_str()?.strip_suffix(".rms").and_then(decode_name))
            .collect()
    }
}

/// A file name for any store name: letters, digits, '-' and '.' stay, the rest is "_XXXX".
pub fn encode_name(name: &str) -> String {
    let mut out = String::new();
    for u in name.encode_utf16() {
        match char::from_u32(u as u32) {
            Some(c) if c.is_ascii_alphanumeric() || c == '-' || c == '.' => out.push(c),
            _ => out.push_str(&format!("_{u:04X}")),
        }
    }
    out
}

fn decode_name(file: &str) -> Option<String> {
    let mut units = Vec::new();
    let b = file.as_bytes();
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'_' {
            let hex = file.get(i + 1..i + 5)?;
            units.push(u16::from_str_radix(hex, 16).ok()?);
            i += 5;
        } else {
            units.push(b[i] as u16);
            i += 1;
        }
    }
    String::from_utf16(&units).ok()
}

#[cfg(test)]
mod tests {
    #[test]
    fn store_names_roundtrip() {
        for n in ["save", "Hải tặc/1", "a_b c"] {
            assert_eq!(super::decode_name(&super::encode_name(n)).as_deref(), Some(n));
        }
    }
}
