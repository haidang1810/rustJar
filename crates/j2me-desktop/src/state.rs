//! Save states of the running game (Tệp ▸ Lưu / Tải trạng thái).

use std::path::Path;

use crate::win::Session;

pub fn save(s: &mut Session, path: &Path) -> Result<(), String> {
    j2me_host::savestate::save(&mut s.vm, path)
}

pub fn load(s: &mut Session, path: &Path) -> Result<(), String> {
    j2me_host::savestate::load(&mut s.vm, path)
}
