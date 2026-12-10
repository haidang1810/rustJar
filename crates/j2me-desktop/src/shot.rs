//! Headless runs for testing: run a MIDlet on a virtual clock, feed scripted input and save
//! frames as PNG files.

use j2me_core::{ConsoleStream, Host, Input, Vm, Wake};

/// One scripted input at a virtual time.
pub struct Scripted {
    pub at_ms: u64,
    pub input: Input,
}

/// Parse "x,y@ms" (tap: press and release), "key:code@ms" or "text:chars@ms".
pub fn parse_script(spec: &str) -> Result<Vec<Scripted>, String> {
    let (what, at) = spec.rsplit_once('@').ok_or_else(|| format!("bad input {spec:?}: missing @ms"))?;
    let at_ms: u64 = at.parse().map_err(|_| format!("bad time in {spec:?}"))?;
    if let Some(text) = what.strip_prefix("text:") {
        return Ok(text
            .encode_utf16()
            .map(|c| Scripted { at_ms, input: Input::Char(c) })
            .collect());
    }
    if let Some(code) = what.strip_prefix("key:") {
        let k: i32 = code.parse().map_err(|_| format!("bad key in {spec:?}"))?;
        return Ok(vec![
            Scripted { at_ms, input: Input::KeyPressed(k) },
            Scripted { at_ms: at_ms + 50, input: Input::KeyReleased(k) },
        ]);
    }
    let (x, y) = what.split_once(',').ok_or_else(|| format!("bad tap {spec:?}"))?;
    let (x, y): (i32, i32) = (x.parse().map_err(|_| "bad x")?, y.parse().map_err(|_| "bad y")?);
    Ok(vec![
        Scripted { at_ms, input: Input::PointerPressed(x, y) },
        Scripted { at_ms: at_ms + 50, input: Input::PointerReleased(x, y) },
    ])
}

struct ShotHost {
    frame: Vec<u32>,
    width: u32,
    height: u32,
    frames: u64,
}

impl Host for ShotHost {
    fn console(&mut self, stream: ConsoleStream, text: &str) {
        crate::print_console(stream, text);
    }
    fn frame(&mut self, argb: &[u32], width: u32, height: u32) {
        self.frame.clear();
        self.frame.extend_from_slice(argb);
        self.width = width;
        self.height = height;
        self.frames += 1;
    }
}

/// Run for `run_ms` of virtual time; save a frame every `every_ms` (if non-zero) and at the end.
pub fn run(
    vm: &mut Vm,
    run_ms: u64,
    mut script: Vec<Scripted>,
    out: &str,
    every_ms: u64,
    realtime: bool,
) -> Result<(), String> {
    script.sort_by_key(|s| s.at_ms);
    let mut script = script.into_iter().peekable();
    let mut host = ShotHost { frame: Vec::new(), width: 0, height: 0, frames: 0 };
    let mut now = 0u64;
    let mut next_shot = if every_ms > 0 { every_ms } else { u64::MAX };
    let mut shot_n = 0;
    let profile = std::env::var_os("J2ME_PROFILE").is_some();
    let mut next_mem = 0u64;
    let wall = std::time::Instant::now();
    while now < run_ms {
        while let Some(s) = script.next_if(|s| s.at_ms <= now) {
            vm.input(s.input);
        }
        let wake = vm.run_until(now, &mut host).map_err(|e| format!("vm error at {now} ms: {e}"))?;
        if now >= next_shot && !host.frame.is_empty() {
            shot_n += 1;
            let path = numbered(out, shot_n);
            write_png(&path, &host.frame, host.width, host.height)?;
            next_shot += every_ms;
        }
        if profile && now >= next_mem {
            next_mem += 5000;
            crate::trim_memory();
            if let Some((_, _, ws, private)) = crate::peak_memory_kb() {
                let st = vm.stats();
                eprintln!(
                    "[mem] t={now} ms private {private} KB ws {ws} KB | rust live {} KB | java heap {} KB, {} objects, {} classes",
                    crate::LIVE_BYTES.load(std::sync::atomic::Ordering::Relaxed) / 1024,
                    st.heap_bytes / 1024,
                    st.objects,
                    st.classes
                );
            }
        }
        let next_input = script.peek().map(|s| s.at_ms).unwrap_or(u64::MAX);
        let target = match wake {
            Wake::Exited => break,
            Wake::At(t) => t,
            Wake::OnInput => u64::MAX,
        };
        let target = target.min(next_input).min(next_shot).min(run_ms);
        if realtime {
            // Sleep until the target, but poll often: sockets make progress in the background.
            let real = wall.elapsed().as_millis() as u64;
            if target > real {
                std::thread::sleep(std::time::Duration::from_millis((target - real).min(10)));
            }
            now = wall.elapsed().as_millis() as u64;
        } else {
            now = target.max(now + 1);
        }
    }
    let st = vm.stats();
    eprintln!(
        "[shot] {now} virtual ms in {} ms, {} frames, {} insns, {} classes, {} objects, heap {} KB, {} GCs",
        wall.elapsed().as_millis(),
        host.frames,
        st.insns,
        st.classes,
        st.objects,
        st.heap_bytes / 1024,
        st.gc_count
    );
    if host.frame.is_empty() {
        return Err("no frame was painted".into());
    }
    write_png(out, &host.frame, host.width, host.height)
}

fn numbered(out: &str, n: u32) -> String {
    match out.rsplit_once('.') {
        Some((stem, ext)) => format!("{stem}_{n:03}.{ext}"),
        None => format!("{out}_{n:03}"),
    }
}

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

pub fn write_png(path: &str, argb: &[u32], w: u32, h: u32) -> Result<(), String> {
    let mut raw = Vec::with_capacity((w as usize * 3 + 1) * h as usize);
    for row in argb.chunks(w as usize) {
        raw.push(0);
        for &p in row {
            raw.extend_from_slice(&[(p >> 16) as u8, (p >> 8) as u8, p as u8]);
        }
    }
    let z = miniz_oxide::deflate::compress_to_vec_zlib(&raw, 6);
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
    std::fs::write(path, out).map_err(|e| format!("{path}: {e}"))
}
