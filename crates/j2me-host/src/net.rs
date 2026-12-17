//! TCP for MIDlets. Each connection has a background thread that connects and then reads into a
//! shared buffer; it signals `Waker` so the window loop runs the VM as soon as data arrives.
//! Writes are queued by the VM and sent from the main thread after each time slice.

use std::collections::{HashMap, VecDeque};
use std::io::{Read, Write};
use std::net::{Shutdown, TcpStream, ToSocketAddrs};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use j2me_core::NetStatus;

/// Wakes the window loop (a Windows auto-reset event; a no-op elsewhere).
#[derive(Clone, Copy)]
pub struct Waker(pub isize);

#[cfg(windows)]
#[link(name = "kernel32")]
extern "system" {
    fn CreateEventW(attr: *const u8, manual: i32, initial: i32, name: *const u16) -> isize;
    fn SetEvent(h: isize) -> i32;
}

impl Default for Waker {
    fn default() -> Self {
        Waker::new()
    }
}

impl Waker {
    pub fn new() -> Waker {
        #[cfg(windows)]
        // SAFETY: plain FFI call creating an unnamed auto-reset event.
        return Waker(unsafe { CreateEventW(std::ptr::null(), 0, 0, std::ptr::null()) });
        #[cfg(not(windows))]
        Waker(0)
    }

    pub fn wake(&self) {
        #[cfg(windows)]
        if self.0 != 0 {
            // SAFETY: the event handle lives as long as the process.
            unsafe { SetEvent(self.0) };
        }
    }
}

struct Shared {
    status: NetStatus,
    input: VecDeque<u8>,
    writer: Option<TcpStream>,
}

struct Conn {
    shared: Arc<Mutex<Shared>>,
    out: Vec<u8>,
}

pub struct Net {
    conns: HashMap<i32, Conn>,
    next: i32,
    waker: Waker,
    /// Log connections to stderr.
    pub verbose: bool,
}

const CONNECT_TIMEOUT: Duration = Duration::from_secs(15);
/// Unread received data held for the game; past it the socket is not read until the game
/// catches up (TCP then slows the server down).
const MAX_INPUT: usize = 16 << 20;

impl Net {
    pub fn new(waker: Waker) -> Net {
        Net { conns: HashMap::new(), next: 1, waker, verbose: true }
    }

    pub fn open(&mut self, host: &str, port: u16) -> i32 {
        let h = self.next;
        self.next += 1;
        let shared = Arc::new(Mutex::new(Shared { status: NetStatus::Connecting, input: VecDeque::new(), writer: None }));
        self.conns.insert(h, Conn { shared: shared.clone(), out: Vec::new() });
        let (host, waker, verbose) = (host.to_string(), self.waker, self.verbose);
        let spawned = std::thread::Builder::new().name(format!("net-{h}")).stack_size(64 << 10).spawn(move || {
            reader(host, port, shared, waker, verbose);
        });
        if spawned.is_err() {
            self.conns.remove(&h);
            return -1;
        }
        h
    }

    pub fn status(&mut self, h: i32) -> NetStatus {
        match self.conns.get(&h) {
            Some(c) => c.shared.lock().map(|s| s.status).unwrap_or(NetStatus::Error),
            None => NetStatus::Closed,
        }
    }

    pub fn available(&mut self, h: i32) -> usize {
        self.conns.get(&h).and_then(|c| c.shared.lock().ok().map(|s| s.input.len())).unwrap_or(0)
    }

    pub fn read(&mut self, h: i32, buf: &mut [u8]) -> usize {
        let Some(c) = self.conns.get(&h) else { return 0 };
        let Ok(mut s) = c.shared.lock() else { return 0 };
        let n = buf.len().min(s.input.len());
        for (d, b) in buf.iter_mut().zip(s.input.drain(..n)) {
            *d = b;
        }
        n
    }

    pub fn write(&mut self, h: i32, data: &[u8]) -> bool {
        let Some(c) = self.conns.get_mut(&h) else { return false };
        let st = c.shared.lock().map(|s| s.status).unwrap_or(NetStatus::Error);
        if matches!(st, NetStatus::Closed | NetStatus::Error) {
            return false;
        }
        c.out.extend_from_slice(data);
        true
    }

    pub fn flush(&mut self) {
        for c in self.conns.values_mut() {
            if c.out.is_empty() {
                continue;
            }
            let Ok(mut s) = c.shared.lock() else { continue };
            let Some(w) = s.writer.as_mut() else { continue }; // still connecting: keep queued
            if netlog() {
                eprintln!("[netlog {}] send {} bytes", stamp(), c.out.len());
            }
            if w.write_all(&c.out).is_err() {
                s.status = NetStatus::Error;
            }
            c.out.clear();
        }
    }

    pub fn close(&mut self, h: i32) {
        if let Some(c) = self.conns.remove(&h) {
            if let Ok(mut s) = c.shared.lock() {
                if let Some(w) = s.writer.as_mut() {
                    let _ = w.write_all(&c.out);
                }
                if let Some(w) = s.writer.take() {
                    let _ = w.shutdown(Shutdown::Both);
                }
                s.status = NetStatus::Closed;
            }
            if self.verbose {
                eprintln!("[net] closed #{h}");
            }
        }
    }
}

fn reader(host: String, port: u16, shared: Arc<Mutex<Shared>>, waker: Waker, verbose: bool) {
    let set = |st: NetStatus| {
        if let Ok(mut s) = shared.lock() {
            s.status = st;
        }
        waker.wake();
    };
    let addr = match (host.as_str(), port).to_socket_addrs().ok().and_then(|mut a| a.next()) {
        Some(a) => a,
        None => {
            if verbose {
                eprintln!("[net] cannot resolve {host}");
            }
            return set(NetStatus::Error);
        }
    };
    let mut stream = match TcpStream::connect_timeout(&addr, CONNECT_TIMEOUT) {
        Ok(s) => s,
        Err(e) => {
            if verbose {
                eprintln!("[net] connect {host}:{port} failed: {e}");
            }
            return set(NetStatus::Error);
        }
    };
    if verbose {
        eprintln!("[net] connected {host}:{port}");
    }
    let _ = stream.set_nodelay(true);
    let writer = stream.try_clone().ok();
    if let Some(w) = &writer {
        let _ = w.set_write_timeout(Some(Duration::from_secs(10)));
    }
    if let Ok(mut s) = shared.lock() {
        s.writer = writer;
        s.status = NetStatus::Open;
    }
    waker.wake();
    let mut buf = vec![0u8; 16 << 10];
    loop {
        match stream.read(&mut buf) {
            Ok(0) => return set(NetStatus::Closed),
            Ok(n) => {
                // A full buffer means the game reads slower than the server sends (a big
                // download under a CPU limit): stop reading until it catches up, and TCP makes
                // the server wait. Dropping the connection here broke such downloads.
                loop {
                    let Ok(mut s) = shared.lock() else { return };
                    if s.status != NetStatus::Open {
                        return; // closed by the game
                    }
                    if s.input.is_empty() || s.input.len() + n <= MAX_INPUT {
                        s.input.extend(&buf[..n]);
                        break;
                    }
                    drop(s);
                    std::thread::sleep(Duration::from_millis(5));
                }
                if netlog() {
                    eprintln!("[netlog {}] recv {n} bytes", stamp());
                }
                waker.wake();
            }
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
            Err(_) => {
                let closed_by_game = shared.lock().map(|s| s.status != NetStatus::Open).unwrap_or(true);
                if !closed_by_game {
                    set(NetStatus::Error);
                }
                return;
            }
        }
    }
}

fn netlog() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("J2ME_NETLOG").is_some())
}

/// Milliseconds since the first log line.
fn stamp() -> u128 {
    static START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    START.get_or_init(std::time::Instant::now).elapsed().as_millis()
}
