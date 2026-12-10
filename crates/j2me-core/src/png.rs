//! PNG decoder producing ARGB pixels (all color types, bit depths 1-16, tRNS, Adam7).
//! CRCs are not checked: many J2ME games ship PNGs with stripped or wrong CRCs.

pub struct Decoded {
    pub width: u32,
    pub height: u32,
    pub pixels: Pixels,
}

pub enum Pixels {
    Argb(Vec<i32>),
    /// Palette images keep one byte per pixel; the palette always has 256 entries (ARGB).
    Indexed { palette: Vec<i32>, index: Vec<u8> },
}

/// Largest image we accept (pixels), against corrupt headers.
const MAX_PIXELS: u64 = 16 << 20;

fn be32(d: &[u8], p: usize) -> Option<u32> {
    Some(u32::from_be_bytes(d.get(p..p + 4)?.try_into().ok()?))
}

pub fn is_png(data: &[u8]) -> bool {
    data.starts_with(b"\x89PNG\r\n\x1a\n")
}

pub fn decode(data: &[u8]) -> Result<Decoded, &'static str> {
    if !is_png(data) {
        return Err("not a PNG");
    }
    let mut p = 8;
    let (mut w, mut h, mut depth, mut ctype, mut interlace) = (0u32, 0u32, 0u8, 0u8, 0u8);
    let mut palette: Vec<u32> = Vec::new();
    let mut trns: Vec<u8> = Vec::new();
    let mut idat: Vec<u8> = Vec::new();
    while p + 8 <= data.len() {
        let len = be32(data, p).ok_or("truncated")? as usize;
        let kind = &data[p + 4..p + 8];
        let body = data.get(p + 8..p + 8 + len).ok_or("truncated chunk")?;
        match kind {
            b"IHDR" => {
                if len < 13 {
                    return Err("bad IHDR");
                }
                w = be32(body, 0).ok_or("bad IHDR")?;
                h = be32(body, 4).ok_or("bad IHDR")?;
                depth = body[8];
                ctype = body[9];
                interlace = body[12];
            }
            b"PLTE" => {
                palette = body.as_chunks::<3>().0.iter().map(|c| 0xFF00_0000 | (c[0] as u32) << 16 | (c[1] as u32) << 8 | c[2] as u32).collect();
            }
            b"tRNS" => trns = body.to_vec(),
            b"IDAT" => idat.extend_from_slice(body),
            b"IEND" => break,
            _ => {}
        }
        p += 12 + len;
    }
    if w == 0 || h == 0 || (w as u64) * (h as u64) > MAX_PIXELS {
        return Err("bad image size");
    }
    let channels: usize = match ctype {
        0 => 1,
        2 => 3,
        3 => 1,
        4 => 2,
        6 => 4,
        _ => return Err("bad color type"),
    };
    if !matches!(depth, 1 | 2 | 4 | 8 | 16) {
        return Err("bad bit depth");
    }
    // Apply tRNS to the palette.
    for (i, &a) in trns.iter().enumerate() {
        if ctype == 3 {
            if let Some(c) = palette.get_mut(i) {
                *c = (*c & 0x00FF_FFFF) | (a as u32) << 24;
            }
        }
    }
    let raw = miniz_oxide::inflate::decompress_to_vec_zlib(&idat).map_err(|_| "bad zlib data")?;
    drop(idat);

    let bits_pp = channels * depth as usize;
    let bpp = bits_pp.div_ceil(8).max(1);
    let (w, h) = (w as usize, h as usize);
    let indexed = ctype == 3;
    let mut argb = if indexed { Vec::new() } else { vec![0i32; w * h] };
    let mut index = if indexed { vec![0u8; w * h] } else { Vec::new() };
    let key: Option<[u16; 3]> = match ctype {
        0 if trns.len() >= 2 => Some([u16::from_be_bytes([trns[0], trns[1]]); 3]),
        2 if trns.len() >= 6 => Some([
            u16::from_be_bytes([trns[0], trns[1]]),
            u16::from_be_bytes([trns[2], trns[3]]),
            u16::from_be_bytes([trns[4], trns[5]]),
        ]),
        _ => None,
    };

    // (x0, y0, dx, dy) of each pass.
    const ADAM7: [(usize, usize, usize, usize); 7] =
        [(0, 0, 8, 8), (4, 0, 8, 8), (0, 4, 4, 8), (2, 0, 4, 4), (0, 2, 2, 4), (1, 0, 2, 2), (0, 1, 1, 2)];
    let passes: &[(usize, usize, usize, usize)] = if interlace == 1 { &ADAM7 } else { &[(0, 0, 1, 1)] };

    let mut pos = 0usize;
    let mut prev: Vec<u8> = Vec::new();
    let mut cur: Vec<u8> = Vec::new();
    for &(x0, y0, dx, dy) in passes {
        if x0 >= w || y0 >= h {
            continue;
        }
        let pw = (w - x0).div_ceil(dx);
        let ph = (h - y0).div_ceil(dy);
        let stride = (pw * bits_pp).div_ceil(8);
        prev.clear();
        prev.resize(stride, 0);
        for row in 0..ph {
            let filter = *raw.get(pos).ok_or("truncated image data")?;
            let line = raw.get(pos + 1..pos + 1 + stride).ok_or("truncated image data")?;
            pos += 1 + stride;
            cur.clear();
            cur.extend_from_slice(line);
            unfilter(filter, &mut cur, &prev, bpp)?;
            let y = y0 + row * dy;
            for i in 0..pw {
                let x = x0 + i * dx;
                if indexed {
                    index[y * w + x] = sample(&cur, i, depth) as u8;
                } else {
                    argb[y * w + x] = pixel(&cur, i, ctype, depth, channels, &palette, key) as i32;
                }
            }
            std::mem::swap(&mut prev, &mut cur);
        }
    }
    let pixels = if indexed {
        let mut pal: Vec<i32> = palette.iter().map(|&c| c as i32).collect();
        pal.resize(256, 0xFF00_0000u32 as i32);
        Pixels::Indexed { palette: pal, index }
    } else {
        Pixels::Argb(argb)
    };
    Ok(Decoded { width: w as u32, height: h as u32, pixels })
}

fn unfilter(filter: u8, cur: &mut [u8], prev: &[u8], bpp: usize) -> Result<(), &'static str> {
    match filter {
        0 => {}
        1 => {
            for i in bpp..cur.len() {
                cur[i] = cur[i].wrapping_add(cur[i - bpp]);
            }
        }
        2 => {
            for i in 0..cur.len() {
                cur[i] = cur[i].wrapping_add(prev[i]);
            }
        }
        3 => {
            for i in 0..cur.len() {
                let left = if i >= bpp { cur[i - bpp] as u16 } else { 0 };
                cur[i] = cur[i].wrapping_add(((left + prev[i] as u16) / 2) as u8);
            }
        }
        4 => {
            for i in 0..cur.len() {
                let a = if i >= bpp { cur[i - bpp] as i16 } else { 0 };
                let b = prev[i] as i16;
                let c = if i >= bpp { prev[i - bpp] as i16 } else { 0 };
                let p = a + b - c;
                let (pa, pb, pc) = ((p - a).abs(), (p - b).abs(), (p - c).abs());
                let pred = if pa <= pb && pa <= pc {
                    a
                } else if pb <= pc {
                    b
                } else {
                    c
                };
                cur[i] = cur[i].wrapping_add(pred as u8);
            }
        }
        _ => return Err("bad filter"),
    }
    Ok(())
}

/// Sample `k` (channel index over the whole row) at `depth` bits, as a value of that depth.
#[inline]
fn sample(line: &[u8], k: usize, depth: u8) -> u16 {
    match depth {
        8 => line[k] as u16,
        16 => u16::from_be_bytes([line[2 * k], line[2 * k + 1]]),
        d => {
            let bit = k * d as usize;
            let byte = line[bit / 8];
            let shift = 8 - d as usize - (bit % 8);
            ((byte >> shift) & ((1u8 << d) - 1)) as u16
        }
    }
}

/// Scale a sample to 8 bits.
#[inline]
fn to8(v: u16, depth: u8) -> u32 {
    match depth {
        1 => v as u32 * 255,
        2 => v as u32 * 85,
        4 => v as u32 * 17,
        8 => v as u32,
        _ => (v >> 8) as u32,
    }
}

fn pixel(line: &[u8], i: usize, ctype: u8, depth: u8, ch: usize, pal: &[u32], key: Option<[u16; 3]>) -> u32 {
    let s = |c: usize| sample(line, i * ch + c, depth);
    match ctype {
        3 => pal.get(s(0) as usize).copied().unwrap_or(0xFF00_0000),
        0 => {
            let v = s(0);
            let g = to8(v, depth);
            let a = if key.is_some_and(|k| k[0] == v) { 0 } else { 0xFF };
            a << 24 | g << 16 | g << 8 | g
        }
        2 => {
            let (r, g, b) = (s(0), s(1), s(2));
            let a = if key == Some([r, g, b]) { 0 } else { 0xFF };
            a << 24 | to8(r, depth) << 16 | to8(g, depth) << 8 | to8(b, depth)
        }
        4 => {
            let g = to8(s(0), depth);
            to8(s(1), depth) << 24 | g << 16 | g << 8 | g
        }
        _ => to8(s(3), depth) << 24 | to8(s(0), depth) << 16 | to8(s(1), depth) << 8 | to8(s(2), depth),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Encode an 8-bit RGBA image without compression (stored deflate blocks).
    fn encode_rgba(w: u32, h: u32, px: &[u32], filter: u8) -> Vec<u8> {
        let mut raw = Vec::new();
        for y in 0..h as usize {
            raw.push(filter);
            let row: Vec<u8> = (0..w as usize)
                .flat_map(|x| {
                    let p = px[y * w as usize + x];
                    [(p >> 16) as u8, (p >> 8) as u8, p as u8, (p >> 24) as u8]
                })
                .collect();
            // filter 1 (Sub) or 0 (None)
            if filter == 1 {
                for i in 0..row.len() {
                    let left = if i >= 4 { row[i - 4] } else { 0 };
                    raw.push(row[i].wrapping_sub(left));
                }
            } else {
                raw.extend_from_slice(&row);
            }
        }
        let z = miniz_oxide::deflate::compress_to_vec_zlib(&raw, 6);
        let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
        let chunk = |out: &mut Vec<u8>, kind: &[u8], body: &[u8]| {
            out.extend_from_slice(&(body.len() as u32).to_be_bytes());
            out.extend_from_slice(kind);
            out.extend_from_slice(body);
            out.extend_from_slice(&[0, 0, 0, 0]);
        };
        let mut ihdr = Vec::new();
        ihdr.extend_from_slice(&w.to_be_bytes());
        ihdr.extend_from_slice(&h.to_be_bytes());
        ihdr.extend_from_slice(&[8, 6, 0, 0, 0]);
        chunk(&mut out, b"IHDR", &ihdr);
        chunk(&mut out, b"IDAT", &z);
        chunk(&mut out, b"IEND", &[]);
        out
    }

    #[test]
    fn rgba_roundtrip() {
        let px: Vec<u32> = (0..12).map(|i| 0x8000_0000u32.wrapping_add(i * 0x0102_0304)).collect();
        for f in [0, 1] {
            let d = decode(&encode_rgba(4, 3, &px, f)).unwrap();
            assert_eq!((d.width, d.height), (4, 3));
            let Pixels::Argb(argb) = d.pixels else { panic!("RGBA decoded as indexed") };
            assert_eq!(argb.iter().map(|&v| v as u32).collect::<Vec<_>>(), px);
        }
    }
}
