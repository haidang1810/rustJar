//! Save-state files: `Vm::save_state` compressed with zlib behind a small header.

use std::path::Path;

use j2me_core::Vm;

const MAGIC: &[u8; 4] = b"J2MZ";
/// Refuse to inflate anything larger (a damaged or hostile file).
const MAX_STATE: usize = 512 << 20;

pub fn save(vm: &mut Vm, path: &Path) -> Result<(), String> {
    let raw = vm.save_state().map_err(|e| e.to_string())?;
    let mut out = MAGIC.to_vec();
    out.extend_from_slice(&miniz_oxide::deflate::compress_to_vec_zlib(&raw, 6));
    // Write next to the target first so a failed write never destroys an older save.
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, &out).and_then(|_| std::fs::rename(&tmp, path)).map_err(|e| format!("{}: {e}", path.display()))
}

/// Load a save state; afterwards the virtual clock continues from the saved time, and
/// System.currentTimeMillis follows the real clock again.
pub fn load(vm: &mut Vm, path: &Path) -> Result<(), String> {
    let data = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let body = data.strip_prefix(MAGIC.as_slice()).ok_or("not a save state file")?;
    let raw = miniz_oxide::inflate::decompress_to_vec_zlib_with_limit(body, MAX_STATE).map_err(|_| "the save state file is damaged".to_string())?;
    vm.load_state(&raw).map_err(|e| e.to_string())?;
    vm.set_epoch_ms(crate::epoch_ms().saturating_sub(vm.now_ms()));
    Ok(())
}
