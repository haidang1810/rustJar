//! Host services shared by the rustJar desktop emulator (`rustjar`) and the headless server
//! (`rustjar-server`): reading jars from disk, record stores as files, TCP sockets, PNG output and
//! scripted headless runs. Nothing here depends on a window system or a sound device.

pub mod control;
pub mod font;
pub mod headless;
pub mod net;
pub mod png;
pub mod savestate;
pub mod store;

use std::path::{Path, PathBuf};

use j2me_core::{ClassPath, ClassSource, ConsoleStream, Jar, NetStatus, Platform, Storage};

pub use net::{Net, Waker};
pub use store::RmsStore;

/// A jar read from disk on demand: only its directory stays in memory.
struct FileStorage {
    file: std::fs::File,
    len: u64,
}

impl Storage for FileStorage {
    fn len(&self) -> u64 {
        self.len
    }
    fn read_at(&self, off: u64, buf: &mut [u8]) -> bool {
        let mut done = 0;
        while done < buf.len() {
            #[cfg(windows)]
            let r = std::os::windows::fs::FileExt::seek_read(&self.file, &mut buf[done..], off + done as u64);
            #[cfg(unix)]
            let r = std::os::unix::fs::FileExt::read_at(&self.file, &mut buf[done..], off + done as u64);
            match r {
                Ok(0) | Err(_) => return false,
                Ok(n) => done += n,
            }
        }
        true
    }
}

pub fn open_jar(path: &Path) -> Result<Jar, String> {
    let name = path.display();
    let file = std::fs::File::open(path).map_err(|e| format!("{name}: {e}"))?;
    let len = file.metadata().map_err(|e| format!("{name}: {e}"))?.len();
    Jar::new(Box::new(FileStorage { file, len })).map_err(|e| format!("{name}: {e}"))
}

/// Classes from a directory tree.
pub struct DirSource(pub PathBuf);

impl ClassSource for DirSource {
    fn read(&self, path: &str) -> Option<Vec<u8>> {
        let rel = path.trim_start_matches('/');
        if rel.split('/').any(|p| p == "..") {
            return None;
        }
        std::fs::read(self.0.join(rel)).ok()
    }
}

/// Jars and directories separated by ';'.
pub fn open_classpath(spec: &str) -> Result<ClassPath, String> {
    let mut sources: Vec<Box<dyn ClassSource>> = Vec::new();
    for part in spec.split(';').filter(|p| !p.is_empty()) {
        let p = PathBuf::from(part);
        if p.is_dir() {
            sources.push(Box::new(DirSource(p)));
        } else {
            sources.push(Box::new(open_jar(&p)?));
        }
    }
    Ok(ClassPath(sources))
}

/// The MIDlet to start when none is given: None means `MIDlet-1` of the manifest; for a jar
/// without one, the first MIDlet class found. Err if there is none.
pub fn pick_midlet(jar: &Jar) -> Result<Option<String>, String> {
    let has_entry = jar.read("META-INF/MANIFEST.MF").is_some_and(|m| String::from_utf8_lossy(&m).contains("MIDlet-1"));
    if has_entry {
        return Ok(None);
    }
    let mut names: Vec<String> = jar.names().filter(|n| n.ends_with(".class")).map(String::from).collect();
    names.sort();
    match j2me_core::find_midlets(jar, &names).first() {
        Some(c) => {
            eprintln!("no MIDlet-1 in the manifest; starting {c}");
            Ok(Some(c.clone()))
        }
        None => Err("no MIDlet class found in the jar".into()),
    }
}

pub fn print_console(stream: ConsoleStream, text: &str) {
    use std::io::Write;
    match stream {
        ConsoleStream::Out => {
            let _ = std::io::stdout().write_all(text.as_bytes());
        }
        ConsoleStream::Err => {
            let _ = std::io::stderr().write_all(text.as_bytes());
        }
    }
}

/// Per-user data folder (settings, saves, save states): `%LOCALAPPDATA%\rustJar` on Windows,
/// `$XDG_DATA_HOME/rustjar` (or `~/.local/share/rustjar`) elsewhere.
pub fn data_dir() -> PathBuf {
    static DIR: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
    DIR.get_or_init(|| {
        let base = if cfg!(windows) {
            std::env::var_os("LOCALAPPDATA").map(PathBuf::from)
        } else {
            std::env::var_os("XDG_DATA_HOME")
                .map(PathBuf::from)
                .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local").join("share")))
        }
        .unwrap_or_else(|| PathBuf::from("."));
        let dir = base.join(if cfg!(windows) { "rustJar" } else { "rustjar" });
        // Earlier versions used "j2me-emu": move it once, saves included.
        let old = base.join("j2me-emu");
        if !dir.exists() && old.is_dir() {
            let _ = std::fs::rename(&old, &dir);
        }
        dir
    })
    .clone()
}

pub fn epoch_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// Record stores, TCP and built-in fonts ([`font`]); sound is left to the core's default
/// (silence). The desktop shell wraps it to add system fonts and sound.
pub struct HostPlatform {
    pub store: RmsStore,
    pub net: Net,
    waker: Waker,
    /// Parsed on first use (the desktop shell draws with system fonts instead).
    fonts: Option<font::Fonts>,
}

impl HostPlatform {
    pub fn new(store: RmsStore) -> HostPlatform {
        let waker = Waker::new();
        HostPlatform { store, net: Net::new(waker), waker, fonts: None }
    }

    fn fonts(&mut self) -> &font::Fonts {
        self.fonts.get_or_insert_with(font::Fonts::new)
    }

    /// Signalled when a socket has news for the VM.
    pub fn waker(&self) -> Waker {
        self.waker
    }
}

impl Platform for HostPlatform {
    fn font_metrics(&mut self, font: i32) -> (i32, i32) {
        self.fonts().metrics(font)
    }
    fn glyph(&mut self, font: i32, ch: u16) -> j2me_core::Glyph {
        self.fonts().glyph(font, ch)
    }
    fn rms_load(&mut self, name: &str) -> Option<Vec<u8>> {
        self.store.load(name)
    }
    fn rms_save(&mut self, name: &str, data: Option<&[u8]>) {
        self.store.save(name, data)
    }
    fn rms_list(&mut self) -> Vec<String> {
        self.store.list()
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
    fn net_close(&mut self, h: i32) {
        self.net.close(h)
    }
}
