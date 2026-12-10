//! Minimal PNG writer (RGB, 8 bits) for screenshots.

fn crc32(data: &[u8]) -> u32 {
    let mut c = 0xFFFF_FFFFu32;
    for &b in data {
        c ^= b as u32;
        for _ in 0..8 {
            c = if c & 1 != 0 { 0xEDB8_8320 ^ (c >> 1) } else { c >> 1 };
        }
    }
    !c
}

/// zlib level for frames streamed to viewers.
pub const FAST: u8 = 2;

/// Encode ARGB pixels (alpha ignored) as a PNG file.
pub fn encode(argb: &[u32], w: u32, h: u32) -> Vec<u8> {
    encode_level(argb, w, h, 6)
}

/// `encode` with a zlib compression level (1 fastest .. 9 smallest).
pub fn encode_level(argb: &[u32], w: u32, h: u32, level: u8) -> Vec<u8> {
    let mut raw = Vec::with_capacity((w as usize * 3 + 1) * h as usize);
    for row in argb.chunks(w.max(1) as usize).take(h as usize) {
        raw.push(0);
        for &p in row {
            raw.extend_from_slice(&[(p >> 16) as u8, (p >> 8) as u8, p as u8]);
        }
    }
    let z = miniz_oxide::deflate::compress_to_vec_zlib(&raw, level);
    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    let mut chunk = |kind: &[u8], body: &[u8]| {
        out.extend_from_slice(&(body.len() as u32).to_be_bytes());
        let start = out.len();
        out.extend_from_slice(kind);
        out.extend_from_slice(body);
        let crc = crc32(&out[start..]);
        out.extend_from_slice(&crc.to_be_bytes());
    };
    let mut ihdr = Vec::new();
    ihdr.extend_from_slice(&w.to_be_bytes());
    ihdr.extend_from_slice(&h.to_be_bytes());
    ihdr.extend_from_slice(&[8, 2, 0, 0, 0]);
    chunk(b"IHDR", &ihdr);
    chunk(b"IDAT", &z);
    chunk(b"IEND", &[]);
    out
}

pub fn write(path: &str, argb: &[u32], w: u32, h: u32) -> Result<(), String> {
    std::fs::write(path, encode(argb, w, h)).map_err(|e| format!("{path}: {e}"))
}
