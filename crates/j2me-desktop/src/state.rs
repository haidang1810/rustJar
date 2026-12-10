//! Save states: the whole VM written to a file and read back.

use std::path::Path;

#[cfg(windows)]
use crate::win::Session;

#[cfg(windows)]
pub fn save(_s: &mut Session, _path: &Path) -> Result<(), String> {
    Err("chưa hỗ trợ".into())
}

#[cfg(windows)]
pub fn load(_s: &mut Session, _path: &Path) -> Result<(), String> {
    Err("chưa hỗ trợ".into())
}
