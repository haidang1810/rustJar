//! Sound output for MMAPI players (Windows: waveOut for PCM, the system MIDI synthesizer through
//! midiOut). Nothing is opened until a game plays a sound, and each output thread closes its
//! device and exits after a few seconds of silence, so games without sound pay nothing.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use j2me_core::audio::{Midi, Pcm, Sound};

use crate::net::Waker;

/// Output format of the PCM mixer.
const OUT_RATE: u32 = 44_100;
/// Close an output device after this long without anything playing.
const IDLE_MS: u64 = 5_000;

struct Voice {
    id: i32,
    pcm: Arc<Pcm>,
    /// Position in source frames, 32.32 fixed point.
    pos: u64,
    /// Plays left including the current one; -1 forever.
    loops: i32,
    /// Volume 0..=256.
    gain: u32,
    playing: bool,
}

struct Seq {
    /// Negative for `Manager.playTone` notes (removed when done, never reported).
    id: i32,
    midi: Arc<Midi>,
    /// Next event to send.
    idx: usize,
    /// Position when not playing; when playing, the position at `origin`.
    pos_us: u64,
    origin: std::time::Instant,
    loops: i32,
    gain: u32,
    playing: bool,
    /// Notes may be sounding: silence them when stopped.
    dirty: bool,
}

impl Seq {
    fn position(&self, now: std::time::Instant) -> u64 {
        if self.playing {
            self.pos_us + now.saturating_duration_since(self.origin).as_micros() as u64
        } else {
            self.pos_us
        }
    }

    fn seek(&mut self, us: u64, now: std::time::Instant) {
        self.pos_us = us.min(self.midi.duration_us);
        self.origin = now;
        self.idx = self.midi.events.partition_point(|e| e.time_us < self.pos_us);
    }
}

#[derive(Default)]
struct State {
    voices: Vec<Voice>,
    seqs: Vec<Seq>,
    finished: Vec<i32>,
    pcm_running: bool,
    midi_running: bool,
    /// Send "all notes off" before anything else (a MIDI player was stopped).
    midi_hush: bool,
}

pub struct Audio {
    /// False: players stay silent (headless runs).
    pub enabled: bool,
    sounds: HashMap<i32, Sound>,
    gains: HashMap<i32, u32>,
    state: Arc<Mutex<State>>,
    waker: Waker,
    next_tone: i32,
    /// Wakes the MIDI thread when its schedule changes.
    #[cfg(windows)]
    midi_wake: isize,
}

impl Audio {
    pub fn new(waker: Waker) -> Audio {
        Audio {
            enabled: true,
            sounds: HashMap::new(),
            gains: HashMap::new(),
            state: Arc::new(Mutex::new(State::default())),
            waker,
            next_tone: -1,
            #[cfg(windows)]
            midi_wake: 0,
        }
    }

    pub fn load(&mut self, id: i32, sound: Sound) {
        self.sounds.insert(id, sound);
    }

    pub fn play(&mut self, id: i32, loops: i32) {
        if !self.enabled {
            return;
        }
        let Some(sound) = self.sounds.get(&id).cloned() else { return };
        let gain = self.gains.get(&id).copied().unwrap_or(256);
        let now = std::time::Instant::now();
        let mut st = self.state.lock().unwrap();
        match sound {
            Sound::Pcm(pcm) => {
                let end = (pcm.frames() as u64) << 32;
                let v = match st.voices.iter_mut().position(|v| v.id == id) {
                    Some(i) => &mut st.voices[i],
                    None => {
                        st.voices.push(Voice { id, pcm, pos: 0, loops, gain, playing: false });
                        st.voices.last_mut().unwrap()
                    }
                };
                if v.pos >= end {
                    v.pos = 0;
                }
                v.loops = loops;
                v.playing = true;
                if !st.pcm_running {
                    st.pcm_running = true;
                    drop(st);
                    self.spawn_pcm();
                }
            }
            Sound::Midi(midi) => {
                let s = match st.seqs.iter_mut().position(|s| s.id == id) {
                    Some(i) => &mut st.seqs[i],
                    None => {
                        let s = Seq { id, midi, idx: 0, pos_us: 0, origin: now, loops, gain, playing: false, dirty: false };
                        st.seqs.push(s);
                        st.seqs.last_mut().unwrap()
                    }
                };
                let pos = if s.pos_us >= s.midi.duration_us { 0 } else { s.pos_us };
                s.seek(pos, now);
                s.loops = loops;
                s.playing = true;
                let spawn = !std::mem::replace(&mut st.midi_running, true);
                drop(st);
                self.start_midi(spawn);
            }
        }
    }

    pub fn stop(&mut self, id: i32) {
        let now = std::time::Instant::now();
        let mut st = self.state.lock().unwrap();
        if let Some(v) = st.voices.iter_mut().find(|v| v.id == id) {
            v.playing = false;
        }
        if let Some(s) = st.seqs.iter_mut().find(|s| s.id == id) {
            if s.playing {
                s.pos_us = s.position(now);
                s.playing = false;
                st.midi_hush = true;
            }
        }
        self.wake_midi();
    }

    pub fn close(&mut self, id: i32) {
        self.stop(id);
        self.sounds.remove(&id);
        self.gains.remove(&id);
        let mut st = self.state.lock().unwrap();
        st.voices.retain(|v| v.id != id);
        st.seqs.retain(|s| s.id != id);
        st.finished.retain(|&f| f != id);
    }

    pub fn volume(&mut self, id: i32, level: i32) {
        let gain = (level.clamp(0, 100) * 256 / 100) as u32;
        self.gains.insert(id, gain);
        let mut st = self.state.lock().unwrap();
        for v in st.voices.iter_mut().filter(|v| v.id == id) {
            v.gain = gain;
        }
        for s in st.seqs.iter_mut().filter(|s| s.id == id) {
            s.gain = gain;
        }
    }

    pub fn seek(&mut self, id: i32, us: u64) {
        let now = std::time::Instant::now();
        let mut st = self.state.lock().unwrap();
        if let Some(v) = st.voices.iter_mut().find(|v| v.id == id) {
            let frame = (us as u128 * v.pcm.rate as u128 / 1_000_000) as u64;
            v.pos = frame.min(v.pcm.frames() as u64) << 32;
        }
        if let Some(s) = st.seqs.iter_mut().find(|s| s.id == id) {
            s.seek(us, now);
            if s.playing {
                st.midi_hush = true;
            }
        }
        self.wake_midi();
    }

    pub fn position(&mut self, id: i32) -> u64 {
        let st = self.state.lock().unwrap();
        if let Some(v) = st.voices.iter().find(|v| v.id == id) {
            return ((v.pos >> 32) as u128 * 1_000_000 / v.pcm.rate.max(1) as u128) as u64;
        }
        if let Some(s) = st.seqs.iter().find(|s| s.id == id) {
            return s.position(std::time::Instant::now()).min(s.midi.duration_us);
        }
        0
    }

    pub fn tone(&mut self, note: i32, duration_ms: i32, volume: i32) {
        if !self.enabled {
            return;
        }
        let id = self.next_tone;
        self.next_tone = if id <= i32::MIN + 1 { -1 } else { id - 1 };
        let midi = Arc::new(j2me_core::audio::tone(note, duration_ms, volume));
        let now = std::time::Instant::now();
        let mut st = self.state.lock().unwrap();
        st.seqs.push(Seq { id, midi, idx: 0, pos_us: 0, origin: now, loops: 1, gain: 256, playing: true, dirty: false });
        let spawn = !std::mem::replace(&mut st.midi_running, true);
        drop(st);
        self.start_midi(spawn);
    }

    pub fn finished(&mut self) -> Vec<i32> {
        std::mem::take(&mut self.state.lock().unwrap().finished)
    }

    /// Start the MIDI thread (`spawn`: it was not running) or tell it the schedule changed.
    fn start_midi(&mut self, spawn: bool) {
        if spawn {
            self.spawn_midi();
        } else {
            self.wake_midi();
        }
    }

    fn wake_midi(&self) {
        #[cfg(windows)]
        if self.midi_wake != 0 {
            // SAFETY: the event lives as long as the process.
            unsafe { win::SetEvent(self.midi_wake) };
        }
    }

    #[cfg(windows)]
    fn spawn_pcm(&mut self) {
        let (state, waker) = (self.state.clone(), self.waker);
        let ok = std::thread::Builder::new().name("audio-pcm".into()).stack_size(64 << 10).spawn(move || win::pcm_thread(state, waker));
        if ok.is_err() {
            self.state.lock().unwrap().pcm_running = false;
        }
    }

    #[cfg(windows)]
    fn spawn_midi(&mut self) {
        if self.midi_wake == 0 {
            // SAFETY: plain FFI call creating an unnamed auto-reset event.
            self.midi_wake = unsafe { win::CreateEventW(std::ptr::null(), 0, 0, std::ptr::null()) };
        }
        let (state, waker, wake) = (self.state.clone(), self.waker, self.midi_wake);
        let ok = std::thread::Builder::new().name("audio-midi".into()).stack_size(64 << 10).spawn(move || win::midi_thread(state, waker, wake));
        if ok.is_err() {
            self.state.lock().unwrap().midi_running = false;
        }
    }

    // Without an implementation for this OS, players stay silent.
    #[cfg(not(windows))]
    fn spawn_pcm(&mut self) {
        self.state.lock().unwrap().pcm_running = false;
    }

    #[cfg(not(windows))]
    fn spawn_midi(&mut self) {
        self.state.lock().unwrap().midi_running = false;
    }
}

/// Mix the playing voices into `out` (interleaved stereo at OUT_RATE). Returns whether any
/// voice was playing.
fn mix(st: &mut State, out: &mut [i16], waker: Waker) -> bool {
    let frames = out.len() / 2;
    let mut acc = vec![0i32; out.len()];
    let mut any = false;
    for v in st.voices.iter_mut().filter(|v| v.playing) {
        any = true;
        let pcm = v.pcm.clone();
        let ch = pcm.channels.max(1) as usize;
        let n = pcm.frames() as u64;
        let step = ((pcm.rate as u64) << 32) / OUT_RATE as u64;
        let end = n << 32;
        for f in 0..frames {
            if v.pos >= end {
                if v.loops == -1 || v.loops > 1 {
                    if v.loops > 1 {
                        v.loops -= 1;
                    }
                    v.pos -= end;
                    if n == 0 {
                        v.playing = false;
                        break;
                    }
                } else {
                    v.playing = false;
                    v.pos = end;
                    st.finished.push(v.id);
                    waker.wake();
                    break;
                }
            }
            let i = (v.pos >> 32) as usize;
            let frac = ((v.pos >> 16) & 0xFFFF) as i32;
            let next = if i + 1 < n as usize { i + 1 } else { i };
            let sample = |c: usize| {
                let a = pcm.samples[i * ch + c.min(ch - 1)] as i32;
                let b = pcm.samples[next * ch + c.min(ch - 1)] as i32;
                a + (((b - a) * frac) >> 16)
            };
            let (l, r) = (sample(0), sample(1));
            acc[f * 2] += (l * v.gain as i32) >> 8;
            acc[f * 2 + 1] += (r * v.gain as i32) >> 8;
            v.pos += step;
        }
    }
    for (o, a) in out.iter_mut().zip(acc) {
        *o = a.clamp(i16::MIN as i32, i16::MAX as i32) as i16;
    }
    any
}

#[cfg(windows)]
mod win {
    use super::*;
    use std::ffi::c_void;
    use std::time::{Duration, Instant};

    #[repr(C, packed(1))]
    struct WaveFormatEx {
        format_tag: u16,
        channels: u16,
        samples_per_sec: u32,
        avg_bytes_per_sec: u32,
        block_align: u16,
        bits_per_sample: u16,
        cb_size: u16,
    }

    #[repr(C)]
    struct WaveHdr {
        data: *mut i16,
        buffer_length: u32,
        bytes_recorded: u32,
        user: usize,
        flags: u32,
        loops: u32,
        next: *mut WaveHdr,
        reserved: usize,
    }

    const WAVE_MAPPER: u32 = u32::MAX;
    const CALLBACK_EVENT: u32 = 0x0005_0000;
    const WHDR_DONE: u32 = 1;
    const INFINITE: u32 = u32::MAX;

    #[link(name = "winmm")]
    extern "system" {
        fn waveOutOpen(h: *mut isize, dev: u32, fmt: *const WaveFormatEx, cb: usize, inst: usize, flags: u32) -> u32;
        fn waveOutPrepareHeader(h: isize, hdr: *mut WaveHdr, size: u32) -> u32;
        fn waveOutUnprepareHeader(h: isize, hdr: *mut WaveHdr, size: u32) -> u32;
        fn waveOutWrite(h: isize, hdr: *mut WaveHdr, size: u32) -> u32;
        fn waveOutReset(h: isize) -> u32;
        fn waveOutClose(h: isize) -> u32;
        fn midiOutOpen(h: *mut isize, dev: u32, cb: usize, inst: usize, flags: u32) -> u32;
        fn midiOutShortMsg(h: isize, msg: u32) -> u32;
        fn midiOutReset(h: isize) -> u32;
        fn midiOutClose(h: isize) -> u32;
    }

    #[link(name = "kernel32")]
    extern "system" {
        pub(super) fn CreateEventW(attr: *const u8, manual: i32, initial: i32, name: *const u16) -> isize;
        pub(super) fn SetEvent(h: isize) -> i32;
        fn CloseHandle(h: isize) -> i32;
        fn WaitForSingleObject(h: isize, ms: u32) -> u32;
        fn WaitForMultipleObjects(n: u32, h: *const isize, all: i32, ms: u32) -> u32;
        fn CreateWaitableTimerExW(attr: *const c_void, name: *const u16, flags: u32, access: u32) -> isize;
        fn SetWaitableTimer(t: isize, due: *const i64, period: i32, f: *const c_void, a: *const c_void, resume: i32) -> i32;
    }

    /// Output buffers of ~23 ms each: about 70 ms of latency.
    const BUF_FRAMES: usize = 1024;
    const NBUF: usize = 3;

    pub(super) fn pcm_thread(state: Arc<Mutex<State>>, waker: Waker) {
        let fmt = WaveFormatEx {
            format_tag: 1,
            channels: 2,
            samples_per_sec: OUT_RATE,
            avg_bytes_per_sec: OUT_RATE * 4,
            block_align: 4,
            bits_per_sample: 16,
            cb_size: 0,
        };
        let hdr_size = std::mem::size_of::<WaveHdr>() as u32;
        // SAFETY: FFI with valid pointers; the buffers and headers outlive the device (it is
        // reset and closed before they are dropped at the end of this function).
        unsafe {
            let event = CreateEventW(std::ptr::null(), 0, 0, std::ptr::null());
            let mut dev: isize = 0;
            if event == 0 || waveOutOpen(&mut dev, WAVE_MAPPER, &fmt, event as usize, 0, CALLBACK_EVENT) != 0 {
                // No sound device: drop what was asked to play so players report their end.
                let mut st = state.lock().unwrap();
                for v in st.voices.iter_mut().filter(|v| v.playing) {
                    v.playing = false;
                }
                st.pcm_running = false;
                if event != 0 {
                    CloseHandle(event);
                }
                return;
            }
            let mut bufs: Vec<Vec<i16>> = (0..NBUF).map(|_| vec![0i16; BUF_FRAMES * 2]).collect();
            let mut hdrs: Vec<WaveHdr> = bufs
                .iter_mut()
                .map(|b| WaveHdr {
                    data: b.as_mut_ptr(),
                    buffer_length: (b.len() * 2) as u32,
                    bytes_recorded: 0,
                    user: 0,
                    flags: 0,
                    loops: 0,
                    next: std::ptr::null_mut(),
                    reserved: 0,
                })
                .collect();
            for h in hdrs.iter_mut() {
                waveOutPrepareHeader(dev, h, hdr_size);
                h.flags |= WHDR_DONE;
            }
            let mut last_sound = Instant::now();
            loop {
                for (h, b) in hdrs.iter_mut().zip(bufs.iter_mut()) {
                    if h.flags & WHDR_DONE == 0 {
                        continue;
                    }
                    let any = mix(&mut state.lock().unwrap(), b, waker);
                    if any {
                        last_sound = Instant::now();
                    }
                    h.flags &= !WHDR_DONE;
                    waveOutWrite(dev, h, hdr_size);
                }
                {
                    let mut st = state.lock().unwrap();
                    if !st.voices.iter().any(|v| v.playing) && last_sound.elapsed() > Duration::from_millis(IDLE_MS) {
                        st.pcm_running = false;
                        break;
                    }
                }
                WaitForSingleObject(event, 200);
            }
            waveOutReset(dev);
            for h in hdrs.iter_mut() {
                waveOutUnprepareHeader(dev, h, hdr_size);
            }
            waveOutClose(dev);
            CloseHandle(event);
        }
    }

    pub(super) fn midi_thread(state: Arc<Mutex<State>>, waker: Waker, wake: isize) {
        // SAFETY: FFI with valid pointers and handles owned by this function.
        unsafe {
            let mut dev: isize = 0;
            // MIDI_MAPPER (device -1): the default synthesizer.
            if midiOutOpen(&mut dev, u32::MAX, 0, 0, 0) != 0 {
                let mut st = state.lock().unwrap();
                st.seqs.retain(|s| s.id > 0);
                for s in st.seqs.iter_mut() {
                    s.playing = false;
                }
                st.midi_running = false;
                return;
            }
            let mut timer = CreateWaitableTimerExW(std::ptr::null(), std::ptr::null(), 0x2, 0x1F_0003);
            if timer == 0 {
                timer = CreateWaitableTimerExW(std::ptr::null(), std::ptr::null(), 0, 0x1F_0003);
            }
            let mut last_sound = Instant::now();
            loop {
                let next_due: Option<u64>;
                {
                    let mut st = state.lock().unwrap();
                    let now = Instant::now();
                    if std::mem::take(&mut st.midi_hush) {
                        for ch in 0..16u32 {
                            // All notes off, all sound off.
                            midiOutShortMsg(dev, 0xB0 | ch | (123 << 8));
                            midiOutShortMsg(dev, 0xB0 | ch | (120 << 8));
                        }
                    }
                    let mut due: Option<u64> = None;
                    let mut finished = Vec::new();
                    for s in st.seqs.iter_mut().filter(|s| s.playing) {
                        last_sound = now;
                        loop {
                            let pos = s.position(now);
                            while let Some(e) = s.midi.events.get(s.idx) {
                                if e.time_us > pos {
                                    break;
                                }
                                let mut m = e.msg;
                                if m[0] & 0xF0 == 0x90 && m[2] > 0 {
                                    m[2] = ((m[2] as u32 * s.gain) >> 8).max(1) as u8;
                                }
                                midiOutShortMsg(dev, m[0] as u32 | (m[1] as u32) << 8 | (m[2] as u32) << 16);
                                s.dirty = true;
                                s.idx += 1;
                            }
                            if s.idx < s.midi.events.len() {
                                let wait = s.midi.events[s.idx].time_us - pos;
                                due = Some(due.map_or(wait, |d| d.min(wait)));
                                break;
                            }
                            if pos < s.midi.duration_us {
                                let wait = s.midi.duration_us - pos;
                                due = Some(due.map_or(wait, |d| d.min(wait)));
                                break;
                            }
                            // End of the sequence.
                            if s.loops == -1 || s.loops > 1 {
                                if s.loops > 1 {
                                    s.loops -= 1;
                                }
                                let over = pos - s.midi.duration_us;
                                s.seek(0, now);
                                s.pos_us = over.min(s.midi.duration_us);
                                if s.midi.duration_us == 0 {
                                    s.playing = false;
                                    break;
                                }
                                continue;
                            }
                            s.playing = false;
                            s.pos_us = s.midi.duration_us;
                            finished.push(s.id);
                            break;
                        }
                    }
                    if !finished.is_empty() {
                        st.seqs.retain(|s| s.id > 0 || s.playing);
                        let reported: Vec<i32> = finished.into_iter().filter(|&id| id > 0).collect();
                        if !reported.is_empty() {
                            st.finished.extend(reported);
                            waker.wake();
                        }
                    }
                    if due.is_none() && last_sound.elapsed() > Duration::from_millis(IDLE_MS) {
                        st.midi_running = false;
                        break;
                    }
                    next_due = due;
                }
                match (next_due, timer) {
                    (Some(us), t) if t != 0 => {
                        let rel = -((us.max(1) * 10) as i64);
                        SetWaitableTimer(t, &rel, 0, std::ptr::null(), std::ptr::null(), 0);
                        WaitForMultipleObjects(2, [wake, t].as_ptr(), 0, INFINITE);
                    }
                    (Some(us), _) => {
                        WaitForSingleObject(wake, (us / 1000).max(1) as u32);
                    }
                    (None, _) => {
                        WaitForSingleObject(wake, 1000);
                    }
                }
            }
            midiOutReset(dev);
            midiOutClose(dev);
            if timer != 0 {
                CloseHandle(timer);
            }
        }
    }
}
