//! What the host provides to MIDP games (fonts, record-store persistence, URLs), and the input
//! events it sends in. The core stays OS-free: the desktop shell implements [`Platform`] with
//! Windows APIs, tests use [`MemPlatform`].

use std::collections::BTreeMap;

use crate::Vm;

/// A rasterized character. `alpha` is `width * height` coverage values, row by row.
#[derive(Debug, Clone, Default)]
pub struct Glyph {
    pub advance: i32,
    /// Offset of the bitmap from the pen position (x) and from the top of the line (y).
    pub left: i32,
    pub top: i32,
    pub width: u32,
    pub height: u32,
    pub alpha: Vec<u8>,
}

/// MIDP font handle bits: face (0, 32 mono, 64 proportional) | style (1 bold, 2 italic,
/// 4 underlined) | size (0 medium, 8 small, 16 large).
pub mod font {
    pub const BOLD: i32 = 1;
    pub const ITALIC: i32 = 2;
    pub const MONOSPACE: i32 = 32;
    pub const SMALL: i32 = 8;
    pub const LARGE: i32 = 16;

    /// Pixel height used by the default fonts.
    pub fn pixel_size(font: i32) -> i32 {
        if font & SMALL != 0 {
            12
        } else if font & LARGE != 0 {
            16
        } else {
            14
        }
    }
}

pub trait Platform {
    /// (line height, ascent) of a MIDP font.
    fn font_metrics(&mut self, font: i32) -> (i32, i32) {
        let h = font::pixel_size(font);
        (h, h * 4 / 5)
    }

    /// Rasterize one UTF-16 code unit. The default draws a box for every visible character.
    fn glyph(&mut self, font: i32, ch: u16) -> Glyph {
        let (h, ascent) = self.font_metrics(font);
        let adv = h / 2 + 1;
        if ch == b' ' as u16 {
            return Glyph { advance: adv, ..Glyph::default() };
        }
        let (w, gh) = ((adv - 2).max(1) as u32, (ascent - 2).max(1) as u32);
        let alpha = (0..gh)
            .flat_map(|y| (0..w).map(move |x| if x == 0 || y == 0 || x == w - 1 || y == gh - 1 { 255 } else { 0 }))
            .collect();
        Glyph { advance: adv, left: 1, top: 2, width: w, height: gh, alpha }
    }

    /// Contents of a record store, or None if it does not exist.
    fn rms_load(&mut self, name: &str) -> Option<Vec<u8>>;

    /// Write a record store; `None` deletes it.
    fn rms_save(&mut self, name: &str, data: Option<&[u8]>);

    fn rms_list(&mut self) -> Vec<String>;

    /// `MIDlet.platformRequest`: open a URL. Returns true if the MIDlet must exit first.
    fn platform_request(&mut self, _url: &str) -> bool {
        false
    }

    // ---- TCP sockets. Calls never block: connecting and reading happen in the background, and
    // the host calls `Vm::run_until` again when something changed. ----

    /// Start connecting; a handle >= 0, or < 0 if networking is unavailable.
    fn net_open(&mut self, _host: &str, _port: u16) -> i32 {
        -1
    }

    fn net_status(&mut self, _h: i32) -> NetStatus {
        NetStatus::Error
    }

    /// Bytes received and not read yet.
    fn net_available(&mut self, _h: i32) -> usize {
        0
    }

    /// Copy received bytes into `buf`; returns how many (0 if none yet).
    fn net_read(&mut self, _h: i32, _buf: &mut [u8]) -> usize {
        0
    }

    /// Queue bytes to send; false if the connection is closed.
    fn net_write(&mut self, _h: i32, _data: &[u8]) -> bool {
        false
    }

    /// Send queued bytes (called after every time slice).
    fn net_flush(&mut self) {}

    fn net_close(&mut self, _h: i32) {}

    // ---- Sound (MMAPI). `id` identifies a player's sound from `audio_load` to `audio_close`.
    // All optional: a host without sound ignores them and players stay silent. ----

    fn audio_load(&mut self, _id: i32, _sound: crate::audio::Sound) {}

    /// Start (or resume) playing; `loops` is the total number of plays, -1 for forever. A sound
    /// that had reached its end starts again from the beginning.
    fn audio_play(&mut self, _id: i32, _loops: i32) {}

    /// Pause, keeping the position.
    fn audio_stop(&mut self, _id: i32) {}

    fn audio_close(&mut self, _id: i32) {}

    /// Volume 0..100.
    fn audio_volume(&mut self, _id: i32, _level: i32) {}

    fn audio_seek(&mut self, _id: i32, _us: u64) {}

    /// Playback position in microseconds.
    fn audio_position(&mut self, _id: i32) -> u64 {
        0
    }

    /// `Manager.playTone`: one note (60 = middle C), fire and forget.
    fn audio_tone(&mut self, _note: i32, _duration_ms: i32, _volume: i32) {}

    /// Sounds that played to their end since the last call (each one at most once).
    fn audio_finished(&mut self) -> Vec<i32> {
        Vec::new()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NetStatus {
    Connecting,
    Open,
    /// The peer closed the connection (buffered data can still be read).
    Closed,
    Error,
}

/// Record stores in memory (tests, or a host that does not persist).
#[derive(Default)]
pub struct MemPlatform {
    pub stores: BTreeMap<String, Vec<u8>>,
}

impl Platform for MemPlatform {
    fn rms_load(&mut self, name: &str) -> Option<Vec<u8>> {
        self.stores.get(name).cloned()
    }
    fn rms_save(&mut self, name: &str, data: Option<&[u8]>) {
        match data {
            Some(d) => {
                self.stores.insert(name.to_string(), d.to_vec());
            }
            None => {
                self.stores.remove(name);
            }
        }
    }
    fn rms_list(&mut self) -> Vec<String> {
        self.stores.keys().cloned().collect()
    }
}

/// MIDP key codes the host sends (Nokia / Sun WTK convention). Digits, `*` and `#` use their
/// character codes.
pub mod keys {
    pub const UP: i32 = -1;
    pub const DOWN: i32 = -2;
    pub const LEFT: i32 = -3;
    pub const RIGHT: i32 = -4;
    pub const FIRE: i32 = -5;
    pub const SOFT_LEFT: i32 = -6;
    pub const SOFT_RIGHT: i32 = -7;
    pub const CLEAR: i32 = -8;
    pub const STAR: i32 = b'*' as i32;
    pub const POUND: i32 = b'#' as i32;
}

/// Input from the host. Pointer coordinates are in screen pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Input {
    KeyPressed(i32),
    KeyReleased(i32),
    KeyRepeated(i32),
    PointerPressed(i32, i32),
    PointerReleased(i32, i32),
    PointerDragged(i32, i32),
    /// A typed character, for text boxes.
    Char(u16),
    Pause,
    Resume,
    /// Ask the MIDlet to exit (destroyApp, then exit).
    Destroy,
}

// Event codes shared with rt/src/javax/microedition/lcdui/EventLoop.java.
pub(crate) mod ev {
    pub const KEY_PRESSED: i32 = 1;
    pub const KEY_RELEASED: i32 = 2;
    pub const KEY_REPEATED: i32 = 3;
    pub const POINTER_PRESSED: i32 = 4;
    pub const POINTER_RELEASED: i32 = 5;
    pub const POINTER_DRAGGED: i32 = 6;
    pub const CHAR: i32 = 7;
    pub const PAUSE: i32 = 11;
    pub const RESUME: i32 = 12;
    pub const DESTROY: i32 = 13;
}

impl Vm {
    pub fn set_platform(&mut self, p: Box<dyn Platform>) {
        self.platform = p;
        self.glyphs.clear();
        self.font_cache.clear();
    }

    /// Queue an input event for the MIDlet's event thread.
    pub fn input(&mut self, e: Input) {
        let ev = match e {
            Input::KeyPressed(k) => [ev::KEY_PRESSED, k, 0],
            Input::KeyReleased(k) => [ev::KEY_RELEASED, k, 0],
            Input::KeyRepeated(k) => [ev::KEY_REPEATED, k, 0],
            Input::PointerPressed(x, y) => [ev::POINTER_PRESSED, x, y],
            Input::PointerReleased(x, y) => [ev::POINTER_RELEASED, x, y],
            Input::PointerDragged(x, y) => {
                // Coalesce drags: only the latest position matters.
                if let Some(last) = self.events.back_mut() {
                    if last[0] == ev::POINTER_DRAGGED {
                        *last = [ev::POINTER_DRAGGED, x, y];
                        return;
                    }
                }
                [ev::POINTER_DRAGGED, x, y]
            }
            Input::Char(c) => [ev::CHAR, c as i32, 0],
            Input::Pause => [ev::PAUSE, 0, 0],
            Input::Resume => [ev::RESUME, 0, 0],
            Input::Destroy => [ev::DESTROY, 0, 0],
        };
        self.post_event(ev);
    }

    /// Type a whole string (clipboard paste) into the current text box.
    pub fn input_text(&mut self, text: &str) {
        for u in text.encode_utf16().filter(|&u| u != b'\r' as u16) {
            self.post_event([ev::CHAR, u as i32, 0]);
        }
    }

    pub(crate) fn post_event(&mut self, ev: [i32; 3]) {
        // A stuck event thread must not make the queue grow without bound (pasted text can be
        // a few thousand characters).
        if self.events.len() < 1 << 16 {
            self.events.push_back(ev);
        }
    }

    pub(crate) fn ensure_glyph(&mut self, font: i32, ch: u16) {
        if !self.glyphs.contains_key(&(font, ch)) {
            let g = self.platform.glyph(font, ch);
            self.glyphs.insert((font, ch), g);
        }
    }

    pub(crate) fn font_metrics(&mut self, font: i32) -> (i32, i32) {
        if let Some(&m) = self.font_cache.get(&font) {
            return m;
        }
        let m = self.platform.font_metrics(font);
        self.font_cache.insert(font, m);
        m
    }
}
