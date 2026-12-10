//! Sound decoding for MMAPI players: WAV (PCM), standard MIDI files and MIDP tone sequences.
//! The host plays the decoded [`Sound`]; it never sees the original bytes.

use std::sync::Arc;

/// Decoded PCM, kept in its original rate and channel count (converting to the output format
/// here would multiply the memory a game's sound effects take).
#[derive(Debug)]
pub struct Pcm {
    pub rate: u32,
    pub channels: u16,
    /// Interleaved samples.
    pub samples: Box<[i16]>,
}

impl Pcm {
    pub fn frames(&self) -> usize {
        self.samples.len() / self.channels.max(1) as usize
    }
}

/// A MIDI event at an absolute time.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MidiEvent {
    pub time_us: u64,
    /// Status byte and up to two data bytes (unused bytes are 0).
    pub msg: [u8; 3],
}

#[derive(Debug, Default)]
pub struct Midi {
    /// Channel messages in time order (meta and system-exclusive events are dropped).
    pub events: Vec<MidiEvent>,
    pub duration_us: u64,
}

#[derive(Debug, Clone)]
pub enum Sound {
    Pcm(Arc<Pcm>),
    Midi(Arc<Midi>),
}

impl Sound {
    pub fn duration_us(&self) -> u64 {
        match self {
            Sound::Pcm(p) => p.frames() as u64 * 1_000_000 / p.rate.max(1) as u64,
            Sound::Midi(m) => m.duration_us,
        }
    }
}

/// Decode by content (the MIME type games pass is often wrong); None if unsupported.
pub fn decode(data: &[u8], mime: &str) -> Option<Sound> {
    if data.starts_with(b"RIFF") && data.get(8..12) == Some(b"WAVE") {
        return parse_wav(data).map(|p| Sound::Pcm(Arc::new(p)));
    }
    if data.starts_with(b"MThd") {
        return parse_midi(data).map(|m| Sound::Midi(Arc::new(m)));
    }
    if mime.eq_ignore_ascii_case("audio/x-tone-seq") {
        return parse_tone_sequence(data).map(|m| Sound::Midi(Arc::new(m)));
    }
    None
}

fn u16le(d: &[u8], p: usize) -> Option<u16> {
    Some(u16::from_le_bytes([*d.get(p)?, *d.get(p + 1)?]))
}
fn u32le(d: &[u8], p: usize) -> Option<u32> {
    Some(u32::from_le_bytes([*d.get(p)?, *d.get(p + 1)?, *d.get(p + 2)?, *d.get(p + 3)?]))
}

/// PCM WAV, 8-bit unsigned or 16-bit signed, any rate and channel count.
fn parse_wav(d: &[u8]) -> Option<Pcm> {
    let mut p = 12;
    let mut fmt: Option<(u16, u16, u32, u16)> = None;
    while p + 8 <= d.len() {
        let id = &d[p..p + 4];
        let len = u32le(d, p + 4)? as usize;
        let body = p + 8;
        if id == b"fmt " {
            fmt = Some((u16le(d, body)?, u16le(d, body + 2)?, u32le(d, body + 4)?, u16le(d, body + 14)?));
        } else if id == b"data" {
            let (format, channels, rate, bits) = fmt?;
            // 1 = PCM, 0xFFFE = WAVE_FORMAT_EXTENSIBLE (PCM in practice).
            if !(format == 1 || format == 0xFFFE) || channels == 0 || rate == 0 {
                return None;
            }
            // Many J2ME WAVs have a wrong data length: take what is there.
            let data = &d[body..(body + len).min(d.len())];
            let samples: Box<[i16]> = match bits {
                8 => data.iter().map(|&b| ((b as i16) - 128) << 8).collect(),
                16 => data.as_chunks::<2>().0.iter().map(|&c| i16::from_le_bytes(c)).collect(),
                _ => return None,
            };
            return Some(Pcm { rate, channels, samples });
        }
        p = body + len + (len & 1);
    }
    None
}

fn be16(d: &[u8], p: usize) -> Option<u16> {
    Some(u16::from_be_bytes([*d.get(p)?, *d.get(p + 1)?]))
}
fn be32(d: &[u8], p: usize) -> Option<u32> {
    Some(u32::from_be_bytes([*d.get(p)?, *d.get(p + 1)?, *d.get(p + 2)?, *d.get(p + 3)?]))
}

/// Variable-length quantity at `*p`.
fn vlq(d: &[u8], p: &mut usize) -> Option<u32> {
    let mut v: u32 = 0;
    for _ in 0..4 {
        let b = *d.get(*p)?;
        *p += 1;
        v = (v << 7) | (b & 0x7F) as u32;
        if b & 0x80 == 0 {
            return Some(v);
        }
    }
    Some(v)
}

/// Standard MIDI file, format 0 or 1, metrical time division.
fn parse_midi(d: &[u8]) -> Option<Midi> {
    let hlen = be32(d, 4)? as usize;
    let ntracks = be16(d, 10)? as usize;
    let division = be16(d, 12)?;
    if division & 0x8000 != 0 || division == 0 {
        return None; // SMPTE time: not used by phone games
    }
    // (tick, order, kind): kind = Tempo(us per quarter) or a channel message.
    enum K {
        Tempo(u32),
        Msg([u8; 3]),
    }
    let mut raw: Vec<(u64, usize, K)> = Vec::new();
    let mut p = 8 + hlen;
    for _ in 0..ntracks {
        if d.get(p..p + 4)? != b"MTrk" {
            break;
        }
        let len = be32(d, p + 4)? as usize;
        let end = (p + 8 + len).min(d.len());
        let mut q = p + 8;
        let mut tick: u64 = 0;
        let mut running: u8 = 0;
        while q < end {
            tick += vlq(d, &mut q)? as u64;
            let mut status = *d.get(q)?;
            if status & 0x80 != 0 {
                q += 1;
            } else {
                status = running;
            }
            match status {
                0xFF => {
                    let ty = *d.get(q)?;
                    q += 1;
                    let l = vlq(d, &mut q)? as usize;
                    if ty == 0x51 && l >= 3 {
                        let t = ((*d.get(q)? as u32) << 16) | ((*d.get(q + 1)? as u32) << 8) | *d.get(q + 2)? as u32;
                        raw.push((tick, raw.len(), K::Tempo(t)));
                    }
                    if ty == 0x2F {
                        q = end;
                        continue;
                    }
                    q += l;
                }
                0xF0 | 0xF7 => {
                    let l = vlq(d, &mut q)? as usize;
                    q += l;
                }
                0x80..=0xEF => {
                    running = status;
                    let n = if matches!(status & 0xF0, 0xC0 | 0xD0) { 1 } else { 2 };
                    let a = *d.get(q)?;
                    let b = if n == 2 { *d.get(q + 1)? } else { 0 };
                    q += n;
                    raw.push((tick, raw.len(), K::Msg([status, a & 0x7F, b & 0x7F])));
                }
                _ => return None,
            }
        }
        p = end;
    }
    raw.sort_by_key(|r| (r.0, r.1));
    let mut events = Vec::with_capacity(raw.len());
    let (mut us_per_q, mut last_tick, mut now) = (500_000u64, 0u64, 0u64);
    for (tick, _, k) in raw {
        now += (tick - last_tick) * us_per_q / division as u64;
        last_tick = tick;
        match k {
            K::Tempo(t) => us_per_q = t.max(1) as u64,
            K::Msg(m) => events.push(MidiEvent { time_us: now, msg: m }),
        }
    }
    Some(Midi { events, duration_us: now })
}

/// One note as MIDI: `note` 0..127 (60 = middle C), `volume` 0..100. Used by
/// `Manager.playTone`.
pub fn tone(note: i32, duration_ms: i32, volume: i32) -> Midi {
    let mut m = Midi::default();
    let n = note.clamp(0, 127) as u8;
    let vel = (volume.clamp(0, 100) * 127 / 100) as u8;
    let dur = duration_ms.max(1) as u64 * 1000;
    m.events.push(MidiEvent { time_us: 0, msg: [0xC0 | TONE_CH, 80, 0] });
    m.events.push(MidiEvent { time_us: 0, msg: [0x90 | TONE_CH, n, vel] });
    m.events.push(MidiEvent { time_us: dur, msg: [0x80 | TONE_CH, n, 0] });
    m.duration_us = dur;
    m
}

/// Channel used for tones (a square-ish lead: General MIDI program 81).
const TONE_CH: u8 = 0;

// ToneControl event codes.
const VERSION: i8 = -2;
const TEMPO: i8 = -3;
const RESOLUTION: i8 = -4;
const BLOCK_START: i8 = -5;
const BLOCK_END: i8 = -6;
const PLAY_BLOCK: i8 = -7;
const SET_VOLUME: i8 = -8;
const REPEAT: i8 = -9;
const SILENCE: i8 = -1;

struct ToneWriter<'a> {
    seq: &'a [i8],
    blocks: [Option<(usize, usize)>; 128],
    unit_us: u64,
    now: u64,
    velocity: u8,
    out: Midi,
}

impl ToneWriter<'_> {
    /// Play the events in `seq[a..b]`, expanding blocks (depth-limited against cycles).
    fn play(&mut self, a: usize, b: usize, depth: u32) {
        let mut i = a;
        let mut repeat = 1u32;
        while i + 1 < b.min(self.seq.len()) {
            let (ev, arg) = (self.seq[i], self.seq[i + 1]);
            i += 2;
            match ev {
                PLAY_BLOCK => {
                    if let (Some((x, y)), true) = (self.blocks[arg as u8 as usize & 127], depth < 8) {
                        for _ in 0..repeat {
                            self.play(x, y, depth + 1);
                        }
                    }
                    repeat = 1;
                }
                SET_VOLUME => self.velocity = (arg.clamp(0, 100) as i32 * 127 / 100) as u8,
                REPEAT => repeat = (arg as u8).max(1) as u32,
                n if n == SILENCE || n >= 0 => {
                    let dur = arg as u8 as u64 * self.unit_us;
                    for _ in 0..repeat {
                        if n >= 0 {
                            let t = self.now;
                            self.out.events.push(MidiEvent { time_us: t, msg: [0x90 | TONE_CH, n as u8, self.velocity] });
                            self.out.events.push(MidiEvent { time_us: t + dur, msg: [0x80 | TONE_CH, n as u8, 0] });
                        }
                        self.now += dur;
                    }
                    repeat = 1;
                }
                _ => {}
            }
        }
    }
}

/// MIDP tone sequence (ToneControl): VERSION, optional TEMPO / RESOLUTION, block definitions,
/// then notes, PLAY_BLOCK, SET_VOLUME and REPEAT events.
pub fn parse_tone_sequence(d: &[u8]) -> Option<Midi> {
    let seq: Vec<i8> = d.iter().map(|&b| b as i8).collect();
    if seq.len() < 2 || seq[0] != VERSION {
        return None;
    }
    let mut i = 2;
    let mut tempo = 120u64; // beats per minute
    let mut resolution = 64u64; // units per whole note
    let mut blocks = [None; 128];
    while i + 1 < seq.len() {
        match seq[i] {
            TEMPO => tempo = seq[i + 1] as u8 as u64 * 4,
            RESOLUTION => resolution = seq[i + 1] as u8 as u64,
            BLOCK_START => {
                let b = seq[i + 1] as u8 as usize & 127;
                let start = i + 2;
                let mut j = start;
                while j + 1 < seq.len() && !(seq[j] == BLOCK_END && seq[j + 1] as u8 as usize & 127 == b) {
                    j += 2;
                }
                blocks[b] = Some((start, j));
                i = j + 2;
                continue;
            }
            _ => break,
        }
        i += 2;
    }
    // A whole note is 4 beats.
    let unit_us = 4 * 60_000_000 / (tempo.max(1) * resolution.max(1));
    let mut w = ToneWriter { seq: &seq, blocks, unit_us, now: 0, velocity: 127, out: Midi::default() };
    w.out.events.push(MidiEvent { time_us: 0, msg: [0xC0 | TONE_CH, 80, 0] });
    w.play(i, seq.len(), 0);
    let mut m = w.out;
    m.events.sort_by_key(|e| e.time_us);
    m.duration_us = w.now;
    Some(m)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wav(bits: u16, channels: u16, rate: u32, data: &[u8]) -> Vec<u8> {
        let mut v = b"RIFF\0\0\0\0WAVEfmt ".to_vec();
        v.extend(16u32.to_le_bytes());
        v.extend(1u16.to_le_bytes());
        v.extend(channels.to_le_bytes());
        v.extend(rate.to_le_bytes());
        v.extend((rate * channels as u32 * bits as u32 / 8).to_le_bytes());
        v.extend((channels * bits / 8).to_le_bytes());
        v.extend(bits.to_le_bytes());
        v.extend(b"data");
        v.extend((data.len() as u32).to_le_bytes());
        v.extend(data);
        v
    }

    #[test]
    fn wav_pcm() {
        let Some(Sound::Pcm(p)) = decode(&wav(16, 1, 22050, &[0x00, 0x80, 0xFF, 0x7F]), "audio/x-wav") else { panic!() };
        assert_eq!((p.rate, p.channels, &*p.samples), (22050, 1, &[-32768, 32767][..]));
        let Some(Sound::Pcm(p)) = decode(&wav(8, 2, 8000, &[128, 255, 0, 128]), "audio/wav") else { panic!() };
        assert_eq!(&*p.samples, &[0, 127 << 8, -128 << 8, 0]);
        assert_eq!(p.frames(), 2);
    }

    #[test]
    fn midi_tempo_and_running_status() {
        // Format 0, 96 ticks per quarter; tempo 1 s per quarter; note on, then (running
        // status) the same note with velocity 0 after one quarter.
        let mut trk = vec![0x00, 0xFF, 0x51, 0x03, 0x0F, 0x42, 0x40, 0x00, 0x90, 60, 100, 0x60, 60, 0, 0x00, 0xFF, 0x2F, 0x00];
        let mut f = b"MThd\0\0\0\x06\0\0\0\x01\0\x60MTrk".to_vec();
        f.extend((trk.len() as u32).to_be_bytes());
        f.append(&mut trk);
        let Some(Sound::Midi(m)) = decode(&f, "audio/midi") else { panic!() };
        assert_eq!(m.events, vec![MidiEvent { time_us: 0, msg: [0x90, 60, 100] }, MidiEvent { time_us: 1_000_000, msg: [0x90, 60, 0] }]);
        assert_eq!(m.duration_us, 1_000_000);
    }

    #[test]
    fn tone_sequence() {
        // version 1, tempo 30*4 = 120 bpm, resolution 64: a quarter note (16 units) = 0.5 s.
        // Block 0 = C4 quarter; play it twice, then a rest of 16 units.
        let seq: Vec<u8> = [-2i8, 1, -3, 30, -5, 0, 60, 16, -6, 0, -9, 2, -7, 0, -1, 16].iter().map(|&b| b as u8).collect();
        let Some(Sound::Midi(m)) = decode(&seq, "audio/x-tone-seq") else { panic!() };
        let notes: Vec<(u64, u8)> = m.events.iter().filter(|e| e.msg[0] & 0xF0 == 0x90).map(|e| (e.time_us, e.msg[1])).collect();
        assert_eq!(notes, vec![(0, 60), (500_000, 60)]);
        assert_eq!(m.duration_us, 1_500_000);
    }
}
