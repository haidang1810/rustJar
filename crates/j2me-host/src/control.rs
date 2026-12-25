//! Remote control of a running emulator, for bots and scripts (the `rustjar-ctl` tool).
//!
//! Each emulator that allows it listens on a TCP port of 127.0.0.1 and writes a small file
//! `<data dir>/instances/<pid>.txt` with the port, a random token and the game, so that
//! `rustjar-ctl devices` can find it. Only programs of this computer can connect, and only with
//! the token.
//!
//! Protocol (one connection may send many commands):
//! - the client sends `TOKEN <token>\n`, then one command per line;
//! - `rms push <bytes> <name>\n` is followed by that many bytes of data;
//! - every command gets `OK <n>\n` and n bytes (text or binary, by command), or `ERR <message>\n`.
//!
//! Command handling happens in the emulator's main loop: the connection thread hands each
//! command over through a channel and wakes the loop.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use j2me_core::{keys, Input, Vm};

use crate::Waker;

// ---------------------------------------------------------------- commands

#[derive(Debug, Clone, PartialEq)]
pub enum Cmd {
    Info,
    Tap(i32, i32),
    Down(i32, i32),
    Move(i32, i32),
    Up(i32, i32),
    Swipe { from: (i32, i32), to: (i32, i32), ms: u64 },
    Key(i32),
    KeyDown(i32),
    KeyUp(i32),
    LongPress(i32, u64),
    Type(String),
    Screencap,
    /// The screen as PNG if it changed since frame number SEQ (for streaming).
    Frame(u64),
    /// Paint at most N times per second (0: always).
    Render(u64),
    /// Change the CPU limit (percent of one core, 0: none) of a running rustjar-server.
    CpuLimit(f64),
    Pixel(i32, i32),
    /// Read a game variable: `Class.field[.field|[i]]...` (see `Vm::peek`).
    Peek(String),
    Call(String),
    Spawn(String),
    Poke(String),
    /// Names of the game's loaded classes containing the text.
    Classes(String),
    SaveState(Option<String>),
    LoadState(Option<String>),
    RmsList,
    RmsPull(String),
    RmsPush(String),
    RmsRm(String),
    Pause,
    Resume,
    Speed(f64),
    Open(String),
    Restart,
    Quit,
}

pub const HELP: &str = "commands:
  info                          game, screen, time, speed, memory, fps
  tap X Y                       touch and release (game pixels)
  down X Y | move X Y | up X Y  touch, drag, release
  swipe X1 Y1 X2 Y2 [MS]        drag from one point to another (default 300 ms)
  key KEY                       press and release a key
  keydown KEY | keyup KEY       hold / release a key
  longpress KEY MS              hold a key for MS milliseconds
  type TEXT                     type characters into a text box
  screencap                     the screen as PNG
  frame SEQ                     for streaming: 8-byte little-endian frame number + PNG, or
                                nothing when the screen has not changed since frame SEQ
  cpu PERCENT                   rustjar-server: change --cpu-limit at run time (0: none)
  render FPS                    paint at most FPS times per second (0: every frame); less
                                CPU while nobody watches
  pixel X Y                     color of a pixel as RRGGBB
  peek CLASS[.FIELD|[i]]...     read a game variable: a class lists its static fields, an
                                object its fields (name:desc picks one of same-named fields)
  classes [TEXT]                the game's loaded classes (containing TEXT)
  call CLASS.METHOD[(DESC)] [ARGS...]   run a game method now and show its result; ARGS are
                                numbers, true/false, null, 'text' or @PATH (an object, as
                                for peek; an instance method takes its object first)
  spawn CLASS.METHOD[(DESC)] [ARGS...]  the same on a new Java thread, for methods that wait
  poke PATH VALUE               set a game variable (VALUE as for call's ARGS)
  savestate [FILE]              save the whole game state (default: the game's state folder)
  loadstate [FILE|latest]       load a state (default: the newest one)
  rms list | rms pull NAME | rms push NAME | rms rm NAME   the game's record stores (saves)
  pause | resume                stop / continue the game clock
  speed X                       game clock speed (0.25 .. 8; 1 is normal)
  open JAR | restart | quit     switch game, restart it, close the emulator
keys: up down left right fire|ok soft1|left_soft soft2|right_soft clear star|* pound|# 0..9, or a MIDP key code";

fn key_code(s: &str) -> Result<i32, String> {
    Ok(match s.to_ascii_lowercase().as_str() {
        "up" => keys::UP,
        "down" => keys::DOWN,
        "left" => keys::LEFT,
        "right" => keys::RIGHT,
        "fire" | "ok" | "select" | "5ok" => keys::FIRE,
        "soft1" | "left_soft" | "softleft" | "lsk" => keys::SOFT_LEFT,
        "soft2" | "right_soft" | "softright" | "rsk" => keys::SOFT_RIGHT,
        "clear" | "c" | "back" => keys::CLEAR,
        "star" | "*" => keys::STAR,
        "pound" | "#" | "hash" => keys::POUND,
        d if d.len() == 1 && d.as_bytes()[0].is_ascii_digit() => d.as_bytes()[0] as i32,
        n => n.parse().map_err(|_| format!("unknown key {s:?}"))?,
    })
}

/// Parse one command line.
pub fn parse(line: &str) -> Result<Cmd, String> {
    // `type TEXT`: the text is taken verbatim after one separator, so a lone space (or
    // leading / trailing spaces) typed by a remote client is not lost.
    let raw = line.trim_start();
    if let Some((word, rest)) = raw.split_once([' ', '\t']) {
        if word.eq_ignore_ascii_case("type") || word.eq_ignore_ascii_case("text") {
            return Ok(Cmd::Type(rest.trim_end_matches(['\r', '\n']).to_string()));
        }
    }
    let line = line.trim();
    let (word, rest) = line.split_once(char::is_whitespace).unwrap_or((line, ""));
    let rest = rest.trim();
    let nums = |n: usize| -> Result<Vec<i64>, String> {
        let v: Vec<i64> = rest.split_whitespace().map(|x| x.parse::<i64>().map_err(|_| format!("bad number {x:?}"))).collect::<Result<_, _>>()?;
        if v.len() < n {
            return Err(format!("{word}: needs {n} numbers"));
        }
        Ok(v)
    };
    let xy = || -> Result<(i32, i32), String> {
        let v = nums(2)?;
        Ok((v[0] as i32, v[1] as i32))
    };
    let opt = |s: &str| if s.is_empty() { None } else { Some(s.to_string()) };
    Ok(match word.to_ascii_lowercase().as_str() {
        "info" => Cmd::Info,
        "tap" => xy().map(|(x, y)| Cmd::Tap(x, y))?,
        "down" => xy().map(|(x, y)| Cmd::Down(x, y))?,
        "move" => xy().map(|(x, y)| Cmd::Move(x, y))?,
        "up" => xy().map(|(x, y)| Cmd::Up(x, y))?,
        "swipe" => {
            let v = nums(4)?;
            Cmd::Swipe { from: (v[0] as i32, v[1] as i32), to: (v[2] as i32, v[3] as i32), ms: v.get(4).map_or(300, |&m| m.max(1) as u64) }
        }
        "key" => Cmd::Key(key_code(rest)?),
        "keydown" => Cmd::KeyDown(key_code(rest)?),
        "keyup" => Cmd::KeyUp(key_code(rest)?),
        "longpress" => {
            let (k, ms) = rest.split_once(char::is_whitespace).ok_or("longpress KEY MS")?;
            Cmd::LongPress(key_code(k)?, ms.trim().parse().map_err(|_| "bad milliseconds")?)
        }
        "type" | "text" => Cmd::Type(rest.to_string()),
        "screencap" | "screenshot" => Cmd::Screencap,
        "frame" => Cmd::Frame(rest.parse().map_err(|_| "frame SEQ (0 for the first)")?),
        "cpu" | "cpulimit" => {
            let pct: f64 = rest.trim_end_matches('%').trim().parse().map_err(|_| "cpu PERCENT (0: no limit)")?;
            if !(0.0..=6400.0).contains(&pct) {
                return Err("cpu: 0 .. 6400 (percent of one core)".into());
            }
            Cmd::CpuLimit(pct)
        }
        "render" => Cmd::Render(rest.trim_end_matches("fps").trim().parse().map_err(|_| "render FPS (0: every frame)")?),
        "pixel" => xy().map(|(x, y)| Cmd::Pixel(x, y))?,
        "peek" | "get" => Cmd::Peek(rest.to_string()),
        "classes" => Cmd::Classes(rest.to_string()),
        "call" => Cmd::Call(rest.to_string()),
        "spawn" => Cmd::Spawn(rest.to_string()),
        "poke" | "set" => Cmd::Poke(rest.to_string()),
        "savestate" | "save" => Cmd::SaveState(opt(rest)),
        "loadstate" | "load" => Cmd::LoadState(opt(rest).filter(|r| r != "latest")),
        "rms" => {
            let (sub, name) = rest.split_once(char::is_whitespace).unwrap_or((rest, ""));
            let name = name.trim().to_string();
            match sub {
                "list" | "ls" => Cmd::RmsList,
                "pull" if !name.is_empty() => Cmd::RmsPull(name),
                "push" if !name.is_empty() => Cmd::RmsPush(name),
                "rm" | "delete" if !name.is_empty() => Cmd::RmsRm(name),
                _ => return Err("rms list | rms pull NAME | rms push NAME | rms rm NAME".into()),
            }
        }
        "pause" => Cmd::Pause,
        "resume" => Cmd::Resume,
        "speed" => {
            let s: f64 = rest.trim_end_matches('x').parse().map_err(|_| "speed X (0.25 .. 8)")?;
            if !(0.1..=16.0).contains(&s) {
                return Err("speed must be between 0.25 and 8".into());
            }
            Cmd::Speed(s)
        }
        "open" if !rest.is_empty() => Cmd::Open(rest.to_string()),
        "restart" => Cmd::Restart,
        "quit" | "exit" => Cmd::Quit,
        "help" | "" => return Err(HELP.into()),
        _ => return Err(format!("unknown command {word:?}; try help")),
    })
}

/// The inputs of a touch / key command, with their delays in ms (None for other commands).
pub fn inputs(cmd: &Cmd) -> Option<Vec<(u64, Input)>> {
    Some(match *cmd {
        Cmd::Tap(x, y) => vec![(0, Input::PointerPressed(x, y)), (60, Input::PointerReleased(x, y))],
        Cmd::Down(x, y) => vec![(0, Input::PointerPressed(x, y))],
        Cmd::Move(x, y) => vec![(0, Input::PointerDragged(x, y))],
        Cmd::Up(x, y) => vec![(0, Input::PointerReleased(x, y))],
        Cmd::Swipe { from, to, ms } => {
            let steps = (ms / 16).clamp(2, 120);
            let mut v = vec![(0, Input::PointerPressed(from.0, from.1))];
            for i in 1..=steps {
                let f = |a: i32, b: i32| a + ((b - a) as i64 * i as i64 / steps as i64) as i32;
                v.push((ms * i / steps, Input::PointerDragged(f(from.0, to.0), f(from.1, to.1))));
            }
            v.push((ms + 16, Input::PointerReleased(to.0, to.1)));
            v
        }
        Cmd::Key(k) => vec![(0, Input::KeyPressed(k)), (80, Input::KeyReleased(k))],
        Cmd::KeyDown(k) => vec![(0, Input::KeyPressed(k))],
        Cmd::KeyUp(k) => vec![(0, Input::KeyReleased(k))],
        Cmd::LongPress(k, ms) => {
            // Key repeats while held, like a phone (after 500 ms, every 100 ms).
            let mut v = vec![(0, Input::KeyPressed(k))];
            let mut t = 500;
            while t < ms {
                v.push((t, Input::KeyRepeated(k)));
                t += 100;
            }
            v.push((ms, Input::KeyReleased(k)));
            v
        }
        Cmd::Type(ref s) => s.encode_utf16().map(|c| (0, Input::Char(c))).collect(),
        _ => return None,
    })
}

// ---------------------------------------------------------------- replies

pub struct Reply {
    pub ok: bool,
    pub data: Vec<u8>,
}

impl Reply {
    pub fn ok(text: impl Into<String>) -> Reply {
        Reply { ok: true, data: text.into().into_bytes() }
    }
    pub fn data(data: Vec<u8>) -> Reply {
        Reply { ok: true, data }
    }
    pub fn err(msg: impl Into<String>) -> Reply {
        Reply { ok: false, data: msg.into().into_bytes() }
    }
    pub fn from(r: Result<String, String>) -> Reply {
        match r {
            Ok(t) => Reply::ok(t),
            Err(e) => Reply::err(e),
        }
    }
}

/// The last frame shown, in game pixels.
pub struct Frame<'a> {
    pub argb: &'a [u32],
    pub width: u32,
    pub height: u32,
    /// Number of frames shown so far (changes with every new frame).
    pub seq: u64,
}

/// Handle the commands that only need the VM and the last frame; None for the others (the
/// shell handles those: inputs, states, clock, game switching).
pub fn execute_common(vm: &mut Vm, frame: Option<Frame>, cmd: &Cmd, data: &[u8]) -> Option<Reply> {
    Some(match cmd {
        Cmd::Screencap => match frame {
            Some(f) if !f.argb.is_empty() => Reply::data(crate::png::encode(f.argb, f.width, f.height)),
            _ => Reply::err("nothing on the screen yet"),
        },
        Cmd::Frame(since) => match frame {
            Some(f) if !f.argb.is_empty() && f.seq != *since => {
                let mut out = f.seq.to_le_bytes().to_vec();
                // Streamed many times per second: fast compression (about 3x cheaper than the
                // default level, frames about a third larger).
                out.extend(crate::png::encode_level(f.argb, f.width, f.height, crate::png::FAST));
                Reply::data(out)
            }
            _ => Reply::data(Vec::new()),
        },
        Cmd::Render(fps) => {
            vm.set_render(1000u64.checked_div(*fps).unwrap_or(0), false);
            Reply::ok(if *fps == 0 { "painting every frame".to_string() } else { format!("painting at most {fps} times per second") })
        }
        Cmd::Pixel(x, y) => match frame {
            Some(f) if *x >= 0 && *y >= 0 && (*x as u32) < f.width && (*y as u32) < f.height => {
                Reply::ok(format!("{:06X}", f.argb[*y as usize * f.width as usize + *x as usize] & 0xFF_FFFF))
            }
            Some(_) => Reply::err("outside the screen"),
            None => Reply::err("nothing on the screen yet"),
        },
        Cmd::Peek(path) => Reply::from(vm.peek(path)),
        Cmd::Classes(filter) => Reply::ok(vm.loaded_classes(filter)),
        Cmd::Call(spec) => Reply::from(vm.call(spec)),
        Cmd::Spawn(spec) => Reply::from(vm.spawn(spec)),
        Cmd::Poke(args) => Reply::from(match args.trim().split_once(char::is_whitespace) {
            Some((path, value)) => vm.poke(path, value.trim()),
            None => Err("poke PATH VALUE".to_string()),
        }),
        Cmd::RmsList => Reply::ok(vm.rms_names().join("\n")),
        Cmd::RmsPull(n) => match vm.rms_read(n) {
            Some(d) => Reply::data(d),
            None => Reply::err(format!("no record store {n:?}")),
        },
        Cmd::RmsPush(n) => {
            vm.rms_write(n, Some(data));
            Reply::ok(format!("{} bytes written to {n:?} (the game sees them when it opens the store again)", data.len()))
        }
        Cmd::RmsRm(n) => {
            vm.rms_write(n, None);
            Reply::ok(format!("{n:?} deleted"))
        }
        _ => return None,
    })
}

/// "key=value" lines about the VM and this process.
pub fn info_lines(vm: &Vm, game: &str, clock: &Clock, fps: f64) -> String {
    let st = vm.stats();
    let (w, h) = vm.screen_size();
    let mut s = format!(
        "game={game}\nscreen={w}x{h}\ntime_ms={}\nspeed={}\npaused={}\nfps={fps:.1}\nheap_kb={}\nobjects={}\nclasses={}\n",
        vm.now_ms(),
        clock.speed(),
        clock.paused(),
        st.heap_bytes / 1024,
        st.objects,
        st.classes
    );
    if let Some(kb) = memory_kb() {
        s.push_str(&format!("memory_kb={kb}\n"));
    }
    s.push_str(&format!("pid={}\n", std::process::id()));
    s
}

/// Memory used by this process in KB: private bytes on Windows, resident size elsewhere.
pub fn memory_kb() -> Option<u64> {
    #[cfg(windows)]
    {
        #[repr(C)]
        #[derive(Default)]
        struct Counters {
            cb: u32,
            page_fault_count: u32,
            peak_working_set: usize,
            working_set: usize,
            quota_peak_paged_pool: usize,
            quota_paged_pool: usize,
            quota_peak_non_paged_pool: usize,
            quota_non_paged_pool: usize,
            pagefile_usage: usize,
            peak_pagefile_usage: usize,
        }
        #[link(name = "kernel32")]
        extern "system" {
            fn GetCurrentProcess() -> isize;
            fn K32GetProcessMemoryInfo(process: isize, counters: *mut Counters, cb: u32) -> i32;
        }
        let mut c = Counters { cb: std::mem::size_of::<Counters>() as u32, ..Default::default() };
        // SAFETY: plain FFI call with a correctly sized, writable struct.
        let ok = unsafe { K32GetProcessMemoryInfo(GetCurrentProcess(), &mut c, c.cb) };
        (ok != 0).then_some(c.pagefile_usage as u64 / 1024)
    }
    #[cfg(not(windows))]
    {
        let s = std::fs::read_to_string("/proc/self/status").ok()?;
        s.lines().find_map(|l| l.strip_prefix("VmRSS:")).and_then(|v| v.trim().trim_end_matches("kB").trim().parse().ok())
    }
}

// ---------------------------------------------------------------- the game clock

/// Virtual milliseconds that follow the wall clock at a chosen speed, and can stop.
pub struct Clock {
    origin: Instant,
    base: u64,
    speed: f64,
    paused: bool,
}

impl Default for Clock {
    fn default() -> Self {
        Clock::new()
    }
}

impl Clock {
    pub fn new() -> Clock {
        Clock { origin: Instant::now(), base: 0, speed: 1.0, paused: false }
    }
    pub fn now(&self) -> u64 {
        if self.paused {
            self.base
        } else {
            self.base + (self.origin.elapsed().as_secs_f64() * 1000.0 * self.speed) as u64
        }
    }
    /// Continue from `ms` (after loading a state).
    pub fn set_now(&mut self, ms: u64) {
        self.base = ms;
        self.origin = Instant::now();
    }
    pub fn speed(&self) -> f64 {
        self.speed
    }
    pub fn set_speed(&mut self, s: f64) {
        let n = self.now();
        self.speed = s;
        self.set_now(n);
    }
    pub fn paused(&self) -> bool {
        self.paused
    }
    pub fn pause(&mut self) {
        if !self.paused {
            self.base = self.now();
            self.paused = true;
        }
    }
    pub fn resume(&mut self) {
        if self.paused {
            self.paused = false;
            self.origin = Instant::now();
        }
    }
    /// Real milliseconds until the clock shows `virtual_ms` more (u64::MAX when paused).
    pub fn real_ms(&self, virtual_ms: u64) -> u64 {
        if self.paused || virtual_ms == u64::MAX {
            u64::MAX
        } else {
            (virtual_ms as f64 / self.speed).ceil() as u64
        }
    }
}

// ---------------------------------------------------------------- the server side

/// A command from a client, waiting for its reply.
pub struct Request {
    pub cmd: Cmd,
    /// Data sent with the command (`rms push`).
    pub data: Vec<u8>,
    reply: Sender<Reply>,
}

impl Request {
    pub fn answer(self, r: Reply) {
        let _ = self.reply.send(r);
    }
}

#[derive(Default)]
struct Logs {
    /// Sequence number of the first line kept.
    first: u64,
    lines: std::collections::VecDeque<String>,
    partial: String,
}

const MAX_LOG_LINES: usize = 2000;

/// The control endpoint of one emulator.
pub struct Hub {
    rx: Receiver<Request>,
    logs: Arc<Mutex<Logs>>,
    info_path: PathBuf,
    port: u16,
    token: String,
    kind: String,
    /// A request taken by `wait`, handed out by the next `poll`.
    early: Mutex<Vec<Request>>,
}

pub fn instances_dir() -> PathBuf {
    crate::data_dir().join("instances")
}

fn random_token() -> String {
    use std::hash::{BuildHasher, Hasher};
    let mut s = String::new();
    for i in 0..2u64 {
        let mut h = std::collections::hash_map::RandomState::new().build_hasher();
        h.write_u64(i ^ crate::epoch_ms());
        h.write_u32(std::process::id());
        s.push_str(&format!("{:016x}", h.finish()));
    }
    s
}

impl Hub {
    /// Start listening. `kind` is "desktop" or "server"; `waker` wakes the main loop when a
    /// command arrives.
    pub fn start(kind: &str, waker: Waker) -> std::io::Result<Hub> {
        let listener = TcpListener::bind(("127.0.0.1", 0))?;
        let port = listener.local_addr()?.port();
        let token = random_token();
        let (tx, rx) = channel();
        let logs = Arc::new(Mutex::new(Logs::default()));
        let (tok, lg) = (token.clone(), logs.clone());
        std::thread::Builder::new().name("control".into()).stack_size(128 << 10).spawn(move || {
            for stream in listener.incoming().flatten() {
                let (tx, tok, lg) = (tx.clone(), tok.clone(), lg.clone());
                let _ = std::thread::Builder::new().name("control-conn".into()).stack_size(128 << 10).spawn(move || {
                    let _ = serve(stream, &tok, &tx, &lg, waker);
                });
            }
        })?;
        let dir = instances_dir();
        std::fs::create_dir_all(&dir)?;
        let hub = Hub { rx, logs, info_path: dir.join(format!("{}.txt", std::process::id())), port, token, kind: kind.into(), early: Mutex::new(Vec::new()) };
        hub.set_game("");
        Ok(hub)
    }

    /// Update the game shown by `rustjar-ctl devices`.
    pub fn set_game(&self, game: &str) {
        let text = format!("port={}\ntoken={}\nkind={}\ngame={}\npid={}\n", self.port, self.token, self.kind, game, std::process::id());
        let _ = std::fs::write(&self.info_path, text);
    }

    /// Commands that arrived since the last call.
    pub fn poll(&self) -> Vec<Request> {
        let mut v: Vec<Request> = self.early.lock().map(|mut e| std::mem::take(&mut *e)).unwrap_or_default();
        v.extend(self.rx.try_iter());
        v
    }

    /// Sleep up to `d`, returning early when a command arrives (it is kept for `poll`). Lets
    /// a headless run answer commands at once instead of after its next time slice.
    pub fn wait(&self, d: Duration) {
        if let Ok(req) = self.rx.recv_timeout(d) {
            if let Ok(mut e) = self.early.lock() {
                e.push(req);
            }
        }
    }

    /// A sink for the game's console output (`logcat`).
    pub fn log_sink(&self) -> LogSink {
        LogSink(self.logs.clone())
    }
}

impl Drop for Hub {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.info_path);
    }
}

/// Collects console output for `logcat`.
#[derive(Clone)]
pub struct LogSink(Arc<Mutex<Logs>>);

impl LogSink {
    pub fn write(&self, text: &str) {
        let Ok(mut l) = self.0.lock() else { return };
        l.partial.push_str(text);
        while let Some(i) = l.partial.find('\n') {
            let line: String = l.partial.drain(..=i).collect();
            l.lines.push_back(line.trim_end_matches(['\n', '\r']).to_string());
            if l.lines.len() > MAX_LOG_LINES {
                l.lines.pop_front();
                l.first += 1;
            }
        }
    }
}

fn read_line(r: &mut impl BufRead) -> std::io::Result<Option<String>> {
    let mut s = String::new();
    if r.read_line(&mut s)? == 0 {
        return Ok(None);
    }
    Ok(Some(s.trim_end_matches(['\n', '\r']).to_string()))
}

fn send(w: &mut impl Write, r: &Reply) -> std::io::Result<()> {
    if r.ok {
        w.write_all(format!("OK {}\n", r.data.len()).as_bytes())?;
        w.write_all(&r.data)?;
    } else {
        let msg = String::from_utf8_lossy(&r.data).replace('\n', "\\n");
        w.write_all(format!("ERR {msg}\n").as_bytes())?;
    }
    w.flush()
}

fn serve(stream: TcpStream, token: &str, tx: &Sender<Request>, logs: &Mutex<Logs>, waker: Waker) -> std::io::Result<()> {
    let _ = stream.set_nodelay(true);
    let mut w = stream.try_clone()?;
    let mut r = BufReader::new(stream);
    match read_line(&mut r)? {
        Some(l) if l.strip_prefix("TOKEN ").map(str::trim) == Some(token) => {}
        _ => return send(&mut w, &Reply::err("bad token")),
    }
    while let Some(line) = read_line(&mut r)? {
        if line.trim().is_empty() {
            continue;
        }
        // logcat: answered here from the log buffer. "logs SEQ" -> first line: next SEQ.
        if let Some(seq) = line.strip_prefix("logs ") {
            let since: u64 = seq.trim().parse().unwrap_or(0);
            let l = logs.lock().map_err(|_| std::io::Error::other("logs"))?;
            let start = since.max(l.first);
            let end = l.first + l.lines.len() as u64;
            let mut out = format!("{end}\n");
            for line in l.lines.iter().skip((start - l.first) as usize) {
                out.push_str(line);
                out.push('\n');
            }
            drop(l);
            send(&mut w, &Reply::ok(out))?;
            continue;
        }
        // rms push carries data: "rms push <bytes> <name>".
        let (cmd, data) = if let Some(rest) = line.strip_prefix("rms push ") {
            let (n, name) = rest.trim().split_once(' ').unwrap_or(("", ""));
            let n: usize = n.parse().unwrap_or(usize::MAX);
            if n > 64 << 20 || name.is_empty() {
                send(&mut w, &Reply::err("rms push <bytes> <name>"))?;
                continue;
            }
            let mut buf = vec![0u8; n];
            r.read_exact(&mut buf)?;
            (Ok(Cmd::RmsPush(name.to_string())), buf)
        } else {
            (parse(&line), Vec::new())
        };
        let reply = match cmd {
            Err(e) => Reply::err(e),
            Ok(cmd) => {
                let (rtx, rrx) = channel();
                if tx.send(Request { cmd, data, reply: rtx }).is_err() {
                    return send(&mut w, &Reply::err("the emulator is closing"));
                }
                waker.wake();
                rrx.recv_timeout(Duration::from_secs(60)).unwrap_or_else(|_| Reply::err("no answer from the emulator"))
            }
        };
        send(&mut w, &reply)?;
    }
    Ok(())
}

// ---------------------------------------------------------------- the client side

/// A running emulator found in the instances folder.
#[derive(Debug, Clone)]
pub struct Instance {
    pub pid: u32,
    pub port: u16,
    pub token: String,
    pub kind: String,
    pub game: String,
}

/// Running emulators (files of dead ones are removed), oldest first.
pub fn list_instances() -> Vec<Instance> {
    let dir = instances_dir();
    let Ok(rd) = std::fs::read_dir(&dir) else { return Vec::new() };
    let mut out = Vec::new();
    for e in rd.flatten() {
        let path = e.path();
        let Ok(text) = std::fs::read_to_string(&path) else { continue };
        let get = |k: &str| text.lines().find_map(|l| l.strip_prefix(k).and_then(|v| v.strip_prefix('='))).unwrap_or("").to_string();
        let inst = Instance {
            pid: get("pid").parse().unwrap_or(0),
            port: get("port").parse().unwrap_or(0),
            token: get("token"),
            kind: get("kind"),
            game: get("game"),
        };
        // A file left by an emulator that crashed: nobody listens any more.
        if TcpStream::connect_timeout(&std::net::SocketAddr::from(([127, 0, 0, 1], inst.port)), Duration::from_millis(300)).is_err() {
            let _ = std::fs::remove_file(&path);
            continue;
        }
        let modified = e.metadata().and_then(|m| m.modified()).unwrap_or(std::time::UNIX_EPOCH);
        out.push((modified, inst));
    }
    out.sort_by_key(|x| x.1.pid);
    out.into_iter().map(|x| x.1).collect()
}

/// A connection to one emulator.
pub struct Client {
    r: BufReader<TcpStream>,
    w: TcpStream,
}

impl Client {
    pub fn connect(inst: &Instance) -> Result<Client, String> {
        let s = TcpStream::connect(("127.0.0.1", inst.port)).map_err(|e| format!("connect: {e}"))?;
        let _ = s.set_nodelay(true);
        let mut w = s.try_clone().map_err(|e| e.to_string())?;
        w.write_all(format!("TOKEN {}\n", inst.token).as_bytes()).map_err(|e| e.to_string())?;
        Ok(Client { r: BufReader::new(s), w })
    }

    /// Send a command line (and data for `rms push`); the reply's bytes, or the error.
    pub fn call(&mut self, line: &str, data: Option<&[u8]>) -> Result<Vec<u8>, String> {
        let io = |e: std::io::Error| format!("connection: {e}");
        match data {
            Some(d) => {
                let name = line.trim().strip_prefix("rms push ").ok_or("data only goes with rms push")?;
                self.w.write_all(format!("rms push {} {}\n", d.len(), name.trim()).as_bytes()).map_err(io)?;
                self.w.write_all(d).map_err(io)?;
            }
            None => self.w.write_all(format!("{}\n", line.trim()).as_bytes()).map_err(io)?,
        }
        self.w.flush().map_err(io)?;
        let head = read_line(&mut self.r).map_err(io)?.ok_or("the emulator closed the connection")?;
        if let Some(msg) = head.strip_prefix("ERR ") {
            return Err(msg.replace("\\n", "\n"));
        }
        let n: usize = head.strip_prefix("OK ").and_then(|n| n.trim().parse().ok()).ok_or_else(|| format!("bad reply {head:?}"))?;
        let mut buf = vec![0u8; n];
        self.r.read_exact(&mut buf).map_err(io)?;
        Ok(buf)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_commands() {
        assert_eq!(parse("tap 10 20"), Ok(Cmd::Tap(10, 20)));
        assert_eq!(parse("swipe 1 2 3 4"), Ok(Cmd::Swipe { from: (1, 2), to: (3, 4), ms: 300 }));
        assert_eq!(parse("key soft1"), Ok(Cmd::Key(keys::SOFT_LEFT)));
        assert_eq!(parse("key 5"), Ok(Cmd::Key(b'5' as i32)));
        assert_eq!(parse("longpress up 1200"), Ok(Cmd::LongPress(keys::UP, 1200)));
        assert_eq!(parse("type xin chao"), Ok(Cmd::Type("xin chao".into())));
        assert_eq!(parse("type  "), Ok(Cmd::Type(" ".into())));
        assert_eq!(parse("type a b "), Ok(Cmd::Type("a b ".into())));
        assert_eq!(parse("TEXT x"), Ok(Cmd::Type("x".into())));
        assert_eq!(parse("loadstate latest"), Ok(Cmd::LoadState(None)));
        assert_eq!(parse("rms pull Hải tặc"), Ok(Cmd::RmsPull("Hải tặc".into())));
        assert_eq!(parse("speed 2x"), Ok(Cmd::Speed(2.0)));
        assert_eq!(parse("frame 0"), Ok(Cmd::Frame(0)));
        assert_eq!(parse("render 5"), Ok(Cmd::Render(5)));
        assert_eq!(parse("cpu 50"), Ok(Cmd::CpuLimit(50.0)));
        assert_eq!(parse("cpu 0"), Ok(Cmd::CpuLimit(0.0)));
        assert!(parse("cpu -1").is_err() && parse("cpu x").is_err());
        assert!(parse("tap 10").is_err());
        assert!(parse("fly").is_err());
    }

    #[test]
    fn swipe_ends_where_asked() {
        let v = inputs(&Cmd::Swipe { from: (0, 0), to: (100, 50), ms: 160 }).unwrap();
        assert_eq!(v.first().unwrap().1, Input::PointerPressed(0, 0));
        assert_eq!(v[v.len() - 2].1, Input::PointerDragged(100, 50));
        assert_eq!(v.last().unwrap().1, Input::PointerReleased(100, 50));
    }
}
