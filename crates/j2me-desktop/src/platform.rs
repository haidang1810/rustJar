//! Desktop services for MIDlets: record stores as files, system fonts through GDI (Windows).

use std::collections::HashMap;
use std::path::PathBuf;

use j2me_core::{Glyph, NetStatus, Platform};

use crate::audio::Audio;
use crate::net::{Net, Waker};

pub struct DesktopPlatform {
    /// Where record stores are saved; None keeps them in memory (headless test runs).
    rms_dir: Option<PathBuf>,
    mem: j2me_core::MemPlatform,
    net: Net,
    audio: Audio,
    waker: Waker,
    #[cfg(windows)]
    gdi: gdi::Fonts,
}

impl DesktopPlatform {
    /// Record stores of `game` live in `%LOCALAPPDATA%\j2me-emu\rms\<game>` (or `./rms/<game>`).
    pub fn new(game: &str) -> DesktopPlatform {
        let base = std::env::var_os("LOCALAPPDATA").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."));
        DesktopPlatform::with_dir(Some(base.join("j2me-emu").join("rms").join(encode_name(game))))
    }

    /// In-memory record stores, starting as a copy of the game's saved ones (the files on
    /// disk are never written).
    pub fn snapshot(game: &str) -> DesktopPlatform {
        let real = DesktopPlatform::new(game);
        let mut p = DesktopPlatform::with_dir(None);
        if let Some(dir) = &real.rms_dir {
            if let Ok(rd) = std::fs::read_dir(dir) {
                for e in rd.filter_map(|e| e.ok()) {
                    let file = e.file_name();
                    let Some(name) = file.to_str().and_then(|f| f.strip_suffix(".rms")).and_then(decode_name) else {
                        continue;
                    };
                    if let Ok(data) = std::fs::read(e.path()) {
                        p.mem.stores.insert(name, data);
                    }
                }
            }
        }
        p
    }

    pub fn with_dir(rms_dir: Option<PathBuf>) -> DesktopPlatform {
        let waker = Waker::new();
        DesktopPlatform {
            rms_dir,
            mem: j2me_core::MemPlatform::default(),
            net: Net::new(waker),
            audio: Audio::new(waker),
            waker,
            #[cfg(windows)]
            gdi: gdi::Fonts::new(),
        }
    }

    /// Turn sound output on or off (off for headless runs).
    pub fn set_sound(&mut self, on: bool) {
        self.audio.enabled = on;
    }

    /// Signalled when a socket has news for the VM.
    pub fn waker(&self) -> Waker {
        self.waker
    }

    fn rms_path(&self, dir: &std::path::Path, name: &str) -> PathBuf {
        dir.join(format!("{}.rms", encode_name(name)))
    }
}

/// A file name for any store name: letters, digits, '-' and '.' stay, the rest is "_XXXX".
fn encode_name(name: &str) -> String {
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

impl Platform for DesktopPlatform {
    fn rms_load(&mut self, name: &str) -> Option<Vec<u8>> {
        match &self.rms_dir {
            Some(dir) => std::fs::read(self.rms_path(dir, name)).ok(),
            None => self.mem.rms_load(name),
        }
    }

    fn rms_save(&mut self, name: &str, data: Option<&[u8]>) {
        let Some(dir) = &self.rms_dir else { return self.mem.rms_save(name, data) };
        let path = self.rms_path(dir, name);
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

    fn rms_list(&mut self) -> Vec<String> {
        let Some(dir) = &self.rms_dir else { return self.mem.rms_list() };
        let Ok(rd) = std::fs::read_dir(dir) else { return Vec::new() };
        rd.filter_map(|e| e.ok())
            .filter_map(|e| e.file_name().to_str()?.strip_suffix(".rms").and_then(decode_name))
            .collect()
    }

    #[cfg(windows)]
    fn font_metrics(&mut self, font: i32) -> (i32, i32) {
        self.gdi.metrics(font)
    }

    #[cfg(windows)]
    fn glyph(&mut self, font: i32, ch: u16) -> Glyph {
        self.gdi.glyph(font, ch)
    }

    fn platform_request(&mut self, url: &str) -> bool {
        eprintln!("platformRequest ignored: {url}");
        false
    }

    fn net_open(&mut self, host: &str, port: u16) -> i32 {
        self.net.open(host, port)
    }
    fn net_status(&mut self, h: i32) -> NetStatus {
        self.net.status(h)
    }
    fn net_available(&mut self, h: i32) -> usize {
        self.net.available(h)
    }
    fn net_read(&mut self, h: i32, buf: &mut [u8]) -> usize {
        self.net.read(h, buf)
    }
    fn net_write(&mut self, h: i32, data: &[u8]) -> bool {
        self.net.write(h, data)
    }
    fn net_flush(&mut self) {
        self.net.flush()
    }
    fn audio_load(&mut self, id: i32, sound: j2me_core::audio::Sound) {
        self.audio.load(id, sound);
    }
    fn audio_play(&mut self, id: i32, loops: i32) {
        self.audio.play(id, loops);
    }
    fn audio_stop(&mut self, id: i32) {
        self.audio.stop(id);
    }
    fn audio_close(&mut self, id: i32) {
        self.audio.close(id);
    }
    fn audio_volume(&mut self, id: i32, level: i32) {
        self.audio.volume(id, level);
    }
    fn audio_seek(&mut self, id: i32, us: u64) {
        self.audio.seek(id, us);
    }
    fn audio_position(&mut self, id: i32) -> u64 {
        self.audio.position(id)
    }
    fn audio_tone(&mut self, note: i32, duration_ms: i32, volume: i32) {
        self.audio.tone(note, duration_ms, volume);
    }
    fn audio_finished(&mut self) -> Vec<i32> {
        self.audio.finished()
    }
    fn net_close(&mut self, h: i32) {
        self.net.close(h)
    }
}

#[cfg(windows)]
mod gdi {
    use super::*;
    use crate::win::{wide, CreateFontW};

    #[repr(C)]
    #[derive(Default)]
    struct TextMetricW {
        height: i32,
        ascent: i32,
        descent: i32,
        internal_leading: i32,
        external_leading: i32,
        ave_char_width: i32,
        max_char_width: i32,
        weight: i32,
        overhang: i32,
        aspect_x: i32,
        aspect_y: i32,
        first_char: u16,
        last_char: u16,
        default_char: u16,
        break_char: u16,
        italic: u8,
        underlined: u8,
        struck_out: u8,
        pitch_and_family: u8,
        char_set: u8,
    }

    #[repr(C)]
    #[derive(Default)]
    struct GlyphMetrics {
        black_box_x: u32,
        black_box_y: u32,
        origin_x: i32,
        origin_y: i32,
        cell_inc_x: i16,
        cell_inc_y: i16,
    }

    #[repr(C)]
    struct Fixed {
        fract: u16,
        value: i16,
    }

    #[repr(C)]
    struct Mat2 {
        m11: Fixed,
        m12: Fixed,
        m21: Fixed,
        m22: Fixed,
    }

    #[link(name = "gdi32")]
    extern "system" {
        fn CreateCompatibleDC(dc: isize) -> isize;
        fn SelectObject(dc: isize, o: isize) -> isize;
        fn GetTextMetricsW(dc: isize, tm: *mut TextMetricW) -> i32;
        fn GetGlyphOutlineW(
            dc: isize,
            ch: u32,
            format: u32,
            gm: *mut GlyphMetrics,
            size: u32,
            buf: *mut u8,
            mat: *const Mat2,
        ) -> u32;
    }

    const GGO_GRAY8_BITMAP: u32 = 6;
    const GDI_ERROR: u32 = 0xFFFF_FFFF;

    pub struct Fonts {
        dc: isize,
        /// MIDP font handle -> (HFONT, line height, ascent).
        fonts: HashMap<i32, (isize, i32, i32)>,
    }

    impl Fonts {
        pub fn new() -> Fonts {
            Fonts { dc: unsafe { CreateCompatibleDC(0) }, fonts: HashMap::new() }
        }

        fn select(&mut self, font: i32) -> (i32, i32) {
            let dc = self.dc;
            let &mut (hf, h, a) = self.fonts.entry(font).or_insert_with(|| unsafe {
                // Cell heights close to common phone fonts.
                let px = if font & 8 != 0 {
                    13
                } else if font & 16 != 0 {
                    18
                } else {
                    15
                };
                let weight = if font & 1 != 0 { 700 } else { 400 };
                let face = if font & 32 != 0 { "Courier New" } else { "Tahoma" };
                let hf = CreateFontW(px, 0, 0, 0, weight, (font & 2 != 0) as u32, 0, 0, 1, 0, 0, 4, 0, wide(face).as_ptr());
                SelectObject(dc, hf);
                let mut tm = TextMetricW::default();
                GetTextMetricsW(dc, &mut tm);
                (hf, tm.height, tm.ascent)
            });
            unsafe { SelectObject(dc, hf) };
            (h, a)
        }

        pub fn metrics(&mut self, font: i32) -> (i32, i32) {
            self.select(font)
        }

        pub fn glyph(&mut self, font: i32, ch: u16) -> Glyph {
            let (_, ascent) = self.select(font);
            let mat = Mat2 {
                m11: Fixed { fract: 0, value: 1 },
                m12: Fixed { fract: 0, value: 0 },
                m21: Fixed { fract: 0, value: 0 },
                m22: Fixed { fract: 0, value: 1 },
            };
            let mut gm = GlyphMetrics::default();
            unsafe {
                let size = GetGlyphOutlineW(self.dc, ch as u32, GGO_GRAY8_BITMAP, &mut gm, 0, std::ptr::null_mut(), &mat);
                if size == GDI_ERROR {
                    return Glyph::default();
                }
                if size == 0 {
                    return Glyph { advance: gm.cell_inc_x as i32, ..Glyph::default() };
                }
                let mut buf = vec![0u8; size as usize];
                GetGlyphOutlineW(self.dc, ch as u32, GGO_GRAY8_BITMAP, &mut gm, size, buf.as_mut_ptr(), &mat);
                let (w, h) = (gm.black_box_x, gm.black_box_y);
                let pitch = ((w + 3) & !3) as usize;
                let mut alpha = Vec::with_capacity((w * h) as usize);
                for y in 0..h as usize {
                    for x in 0..w as usize {
                        let v = *buf.get(y * pitch + x).unwrap_or(&0) as u32;
                        alpha.push((v.min(64) * 255 / 64) as u8);
                    }
                }
                Glyph {
                    advance: gm.cell_inc_x as i32,
                    left: gm.origin_x,
                    top: ascent - gm.origin_y,
                    width: w,
                    height: h,
                    alpha,
                }
            }
        }
    }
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
