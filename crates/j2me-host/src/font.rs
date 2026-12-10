//! Built-in fonts for hosts without system fonts (the headless server on Linux): a subset of
//! DejaVu Sans / Sans Bold (Latin, Vietnamese, common symbols) rasterized with anti-aliasing.
//! Sizes follow the desktop shell (Tahoma cells of 13 / 15 / 18 px) so layouts match.

use ab_glyph::{Font as _, FontRef, PxScale, ScaleFont as _};
use j2me_core::{font, Glyph};

static REGULAR: &[u8] = include_bytes!("../fonts/DejaVuSans.ttf");
static BOLD: &[u8] = include_bytes!("../fonts/DejaVuSans-Bold.ttf");

/// DejaVu is wider than the phone fonts games are laid out for: squeeze it a little.
const WIDTH: f32 = 0.88;

pub struct Fonts {
    regular: FontRef<'static>,
    bold: FontRef<'static>,
}

impl Default for Fonts {
    fn default() -> Self {
        Self::new()
    }
}

impl Fonts {
    pub fn new() -> Fonts {
        Fonts {
            regular: FontRef::try_from_slice(REGULAR).expect("built-in font"),
            bold: FontRef::try_from_slice(BOLD).expect("built-in font"),
        }
    }

    /// Cell height in pixels of a MIDP font (same as the desktop shell).
    fn cell(f: i32) -> f32 {
        if f & font::SMALL != 0 {
            13.0
        } else if f & font::LARGE != 0 {
            18.0
        } else {
            15.0
        }
    }

    fn face(&self, f: i32) -> &FontRef<'static> {
        if f & font::BOLD != 0 {
            &self.bold
        } else {
            &self.regular
        }
    }

    fn scale(f: i32) -> PxScale {
        let h = Self::cell(f);
        PxScale { x: h * WIDTH, y: h }
    }

    /// (line height, ascent).
    pub fn metrics(&self, f: i32) -> (i32, i32) {
        let sf = self.face(f).as_scaled(Self::scale(f));
        (Self::cell(f) as i32, sf.ascent().round() as i32)
    }

    /// Rasterize one UTF-16 code unit. Unpaired surrogates and unknown characters get the
    /// font's box glyph.
    pub fn glyph(&self, f: i32, ch: u16) -> Glyph {
        let c = char::from_u32(ch as u32).unwrap_or('\u{FFFD}');
        let face = self.face(f);
        let scale = Self::scale(f);
        let sf = face.as_scaled(scale);
        let (_, ascent) = self.metrics(f);
        let id = face.glyph_id(c);
        let advance = sf.h_advance(id).round() as i32;
        let g = id.with_scale_and_position(scale, ab_glyph::point(0.0, ascent as f32));
        let Some(og) = face.outline_glyph(g) else {
            return Glyph { advance, ..Glyph::default() };
        };
        let b = og.px_bounds();
        let (w, h) = (b.width() as u32, b.height() as u32);
        if w == 0 || h == 0 {
            return Glyph { advance, ..Glyph::default() };
        }
        let mut alpha = vec![0u8; (w * h) as usize];
        og.draw(|x, y, v| {
            if x < w && y < h {
                // A touch of gamma: thin stems stay readable at 13 px without hinting.
                let v = v.clamp(0.0, 1.0).powf(0.8);
                alpha[(y * w + x) as usize] = (v * 255.0).round() as u8;
            }
        });
        Glyph { advance, left: b.min.x as i32, top: b.min.y as i32, width: w, height: h, alpha }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vietnamese_letters_have_real_glyphs() {
        let f = Fonts::new();
        let (h, a) = f.metrics(0);
        assert_eq!(h, 15);
        assert!((10..=13).contains(&a), "ascent {a}");
        let notdef = f.glyph(0, 0x4E00); // not in the subset: the box glyph
        for c in "aÂđƠưộỹẫ₫".encode_utf16() {
            let g = f.glyph(0, c);
            assert!(g.advance > 0 && g.width > 0 && g.height > 0, "{c:#x}");
            assert_ne!(g.alpha, notdef.alpha, "{c:#x} falls back to the box");
        }
        // diacritics sit above the x-height: "ộ" is taller than "o"
        let o = f.glyph(0, 'o' as u16);
        let o2 = f.glyph(0, 'ộ' as u16);
        assert!(o2.top < o.top && o2.height > o.height);
        assert_eq!(f.glyph(0, ' ' as u16).width, 0);
        assert!(f.glyph(font::BOLD, 'W' as u16).advance >= f.glyph(0, 'W' as u16).advance);
        assert!(f.glyph(font::SMALL, 'W' as u16).advance < f.glyph(font::LARGE, 'W' as u16).advance);
    }
}
