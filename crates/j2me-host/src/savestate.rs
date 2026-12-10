//! Save-state files: `Vm::save_state` compressed with zlib behind a small header.

use std::path::{Path, PathBuf};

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

/// Save states kept per game (older ones are deleted when a new one is made).
pub const MAX_STATES: usize = 10;

/// Folder of a game's save states: `<data dir>/states/<game>`, the name kept readable, minus the
/// characters Windows forbids in file names.
pub fn states_dir(game: &str) -> PathBuf {
    let name: String = game.chars().map(|c| if c.is_control() || "<>:\"/\\|?*".contains(c) { '_' } else { c }).collect();
    let name = name.trim_end_matches(['.', ' ']).to_string();
    let base = crate::data_dir().join("states");
    let dir = base.join(if name.is_empty() { "game".to_string() } else { name });
    // Earlier versions named the folder with escapes: move it once.
    let old = base.join(crate::store::encode_name(game));
    if old != dir && old.is_dir() && !dir.exists() {
        let _ = std::fs::rename(&old, &dir);
    }
    dir
}

/// Local date and time as "2026-12-10_14-05-33" (sortable, valid in file names). UTC where the
/// local time zone is not known without a time zone database (Linux).
pub fn local_stamp() -> String {
    #[cfg(windows)]
    {
        #[repr(C)]
        #[derive(Default)]
        struct SystemTime {
            year: u16,
            month: u16,
            day_of_week: u16,
            day: u16,
            hour: u16,
            minute: u16,
            second: u16,
            ms: u16,
        }
        #[link(name = "kernel32")]
        extern "system" {
            fn GetLocalTime(t: *mut SystemTime);
        }
        let mut t = SystemTime::default();
        // SAFETY: plain FFI call filling a struct.
        unsafe { GetLocalTime(&mut t) };
        format!("{:04}-{:02}-{:02}_{:02}-{:02}-{:02}", t.year, t.month, t.day, t.hour, t.minute, t.second)
    }
    #[cfg(not(windows))]
    {
        let secs = crate::epoch_ms() / 1000;
        let (days, rem) = ((secs / 86_400) as i64, secs % 86_400);
        // Civil date from days since 1970-01-01.
        let z = days + 719_468;
        let era = z.div_euclid(146_097);
        let doe = z - era * 146_097;
        let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let d = doy - (153 * mp + 2) / 5 + 1;
        let m = if mp < 10 { mp + 3 } else { mp - 9 };
        let y = yoe + era * 400 + (m <= 2) as i64;
        format!("{y:04}-{m:02}-{d:02}_{:02}-{:02}-{:02}", rem / 3600, rem / 60 % 60, rem % 60)
    }
}

/// Save states of `game`, newest first (by file time).
pub fn list_states(game: &str) -> Vec<PathBuf> {
    let Ok(rd) = std::fs::read_dir(states_dir(game)) else { return Vec::new() };
    let mut v: Vec<(std::time::SystemTime, PathBuf)> = rd
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x.eq_ignore_ascii_case("rjs") || x.eq_ignore_ascii_case("j2ms")))
        .map(|p| (std::fs::metadata(&p).and_then(|m| m.modified()).unwrap_or(std::time::UNIX_EPOCH), p))
        .collect();
    v.sort_by_key(|x| std::cmp::Reverse(x.0));
    v.into_iter().map(|(_, p)| p).collect()
}

/// "10/12/2026  14:05:33" from the date and time at the end of a state's file name
/// ("2026-12-10_14-05-33.rjs"; older versions wrote "<game> 2026-12-10 14.05.33.j2ms").
pub fn state_label(path: &Path) -> String {
    let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("");
    let tail: String = stem.chars().rev().take(19).collect::<Vec<_>>().into_iter().rev().collect();
    let n: Vec<&str> = tail.split(|c: char| !c.is_ascii_digit()).filter(|x| !x.is_empty()).collect();
    match n[..] {
        [y, mo, d, h, mi, se] if y.len() == 4 => format!("{d}/{mo}/{y}  {h}:{mi}:{se}"),
        _ => stem.to_string(),
    }
}

/// Where a new save state of `game` goes; the oldest ones beyond MAX_STATES are deleted.
pub fn new_state_path(game: &str) -> Result<PathBuf, String> {
    let dir = states_dir(game);
    std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    for old in list_states(game).into_iter().skip(MAX_STATES - 1) {
        let _ = std::fs::remove_file(old);
    }
    Ok(dir.join(format!("{}.rjs", local_stamp())))
}
