//! User settings of the window, kept in `<data dir>/j2me-emu/settings.ini` as `key=value` lines.

use std::path::PathBuf;

pub struct Settings {
    /// Show the virtual keypad under the game.
    pub keypad: bool,
    /// Phone screen size given to MIDlets.
    pub screen: (u32, u32),
    /// Window position and size (outer), if saved.
    pub window: Option<(i32, i32, i32, i32)>,
    /// Recently opened jars, newest first.
    pub recent: Vec<String>,
    /// Folder of the last jar opened from the dialog.
    pub last_dir: String,
}

const MAX_RECENT: usize = 8;

impl Default for Settings {
    fn default() -> Self {
        Settings { keypad: true, screen: (240, 320), window: None, recent: Vec::new(), last_dir: String::new() }
    }
}

pub fn data_dir() -> PathBuf {
    std::env::var_os("LOCALAPPDATA").map(PathBuf::from).unwrap_or_else(|| PathBuf::from(".")).join("j2me-emu")
}

fn path() -> PathBuf {
    data_dir().join("settings.ini")
}

impl Settings {
    pub fn load() -> Settings {
        let mut s = Settings::default();
        let Ok(text) = std::fs::read_to_string(path()) else { return s };
        for line in text.lines() {
            let Some((k, v)) = line.split_once('=') else { continue };
            let v = v.trim();
            match k.trim() {
                "keypad" => s.keypad = v != "0",
                "screen" => {
                    if let Some((w, h)) = v.split_once('x') {
                        if let (Ok(w), Ok(h)) = (w.parse::<u32>(), h.parse::<u32>()) {
                            if (64..=1024).contains(&w) && (64..=1024).contains(&h) {
                                s.screen = (w, h);
                            }
                        }
                    }
                }
                "window" => {
                    let n: Vec<i32> = v.split(',').filter_map(|x| x.trim().parse().ok()).collect();
                    if let [x, y, w, h] = n[..] {
                        if w > 100 && h > 100 {
                            s.window = Some((x, y, w, h));
                        }
                    }
                }
                "recent" if !v.is_empty() && s.recent.len() < MAX_RECENT => s.recent.push(v.to_string()),
                "last_dir" => s.last_dir = v.to_string(),
                _ => {}
            }
        }
        s
    }

    pub fn save(&self) {
        let mut t = format!("keypad={}\nscreen={}x{}\n", self.keypad as i32, self.screen.0, self.screen.1);
        if let Some((x, y, w, h)) = self.window {
            t.push_str(&format!("window={x},{y},{w},{h}\n"));
        }
        for r in &self.recent {
            t.push_str(&format!("recent={r}\n"));
        }
        if !self.last_dir.is_empty() {
            t.push_str(&format!("last_dir={}\n", self.last_dir));
        }
        let p = path();
        if let Some(d) = p.parent() {
            let _ = std::fs::create_dir_all(d);
        }
        if let Err(e) = std::fs::write(&p, t) {
            eprintln!("{}: {e}", p.display());
        }
    }

    pub fn add_recent(&mut self, jar: &str) {
        self.recent.retain(|r| !r.eq_ignore_ascii_case(jar));
        self.recent.insert(0, jar.to_string());
        self.recent.truncate(MAX_RECENT);
        if let Some(dir) = std::path::Path::new(jar).parent() {
            self.last_dir = dir.display().to_string();
        }
    }
}
