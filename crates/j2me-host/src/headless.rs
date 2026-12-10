//! Headless runs: a MIDlet on a virtual (or the real) clock, fed by a script of timed inputs
//! and/or live commands, saving frames as PNG files.

use std::sync::mpsc::Receiver;

use j2me_core::{ConsoleStream, Host, Input, Vm, Wake};

/// One scripted input at a time in milliseconds.
pub struct Scripted {
    pub at_ms: u64,
    pub input: Input,
}

/// Parse "x,y@ms" (tap: press and release), "key:code@ms" or "text:chars@ms".
pub fn parse_script(spec: &str) -> Result<Vec<Scripted>, String> {
    let (what, at) = spec.rsplit_once('@').ok_or_else(|| format!("bad input {spec:?}: missing @ms"))?;
    let at_ms: u64 = at.parse().map_err(|_| format!("bad time in {spec:?}"))?;
    let inputs = parse_inputs(what)?;
    Ok(inputs.into_iter().map(|(dt, input)| Scripted { at_ms: at_ms + dt, input }).collect())
}

/// Inputs for "x,y" (tap), "key:code" or "text:chars", each with its delay in ms.
pub fn parse_inputs(what: &str) -> Result<Vec<(u64, Input)>, String> {
    if let Some(text) = what.strip_prefix("text:") {
        return Ok(text.encode_utf16().map(|c| (0, Input::Char(c))).collect());
    }
    if let Some(code) = what.strip_prefix("key:") {
        let k: i32 = code.trim().parse().map_err(|_| format!("bad key {code:?}"))?;
        return Ok(vec![(0, Input::KeyPressed(k)), (50, Input::KeyReleased(k))]);
    }
    let (x, y) = what.split_once(',').ok_or_else(|| format!("bad tap {what:?}"))?;
    let (x, y): (i32, i32) = (x.trim().parse().map_err(|_| "bad x")?, y.trim().parse().map_err(|_| "bad y")?);
    Ok(vec![(0, Input::PointerPressed(x, y)), (50, Input::PointerReleased(x, y))])
}

/// A live command (from stdin, for example).
pub enum Command {
    /// Inputs with their delays from now.
    Inputs(Vec<(u64, Input)>),
    /// Save the current frame.
    Shot(String),
    /// Save the VM state to a file / load it.
    SaveState(String),
    LoadState(String),
    Quit,
}

pub struct Options {
    /// Stop after this much time (u64::MAX: until the MIDlet exits or Quit).
    pub run_ms: u64,
    /// Final screenshot (and the name pattern for periodic ones).
    pub out: Option<String>,
    /// Save a frame every `every_ms` (0: never).
    pub every_ms: u64,
    /// Follow the wall clock (network games) instead of jumping between wake-up times.
    pub realtime: bool,
    /// Game name (save-state folder, `rustjar-ctl devices`).
    pub game: String,
    /// Real-time runs: use at most this share of one CPU core (e.g. 0.5), sleeping when the
    /// game would use more. None: no limit.
    pub cpu_limit: Option<f64>,
    /// Stop with an error when this process uses more memory (KB, see control::memory_kb).
    pub max_memory_kb: Option<u64>,
}

/// What a run produced.
pub struct Outcome {
    pub ms: u64,
    pub frames: u64,
    /// The MIDlet ended (notifyDestroyed).
    pub exited: bool,
    /// A quit command ended the run.
    pub quit: bool,
}

struct FrameHost {
    frame: Vec<u32>,
    width: u32,
    height: u32,
    frames: u64,
    log: Option<crate::control::LogSink>,
}

impl Host for FrameHost {
    fn console(&mut self, stream: ConsoleStream, text: &str) {
        crate::print_console(stream, text);
        if let Some(l) = &self.log {
            l.write(text);
        }
    }
    fn frame(&mut self, argb: &[u32], width: u32, height: u32) {
        self.frame.clear();
        self.frame.extend_from_slice(argb);
        self.width = width;
        self.height = height;
        self.frames += 1;
    }
}

impl FrameHost {
    fn save(&self, path: &str) -> Result<(), String> {
        if self.frame.is_empty() {
            return Err("no frame was painted".into());
        }
        crate::png::write(path, &self.frame, self.width, self.height)
    }
}

fn insert(pending: &mut std::collections::VecDeque<Scripted>, now: u64, list: Vec<(u64, Input)>) {
    for (dt, input) in list {
        let s = Scripted { at_ms: now + dt, input };
        let i = pending.partition_point(|p| p.at_ms <= s.at_ms);
        pending.insert(i, s);
    }
}

/// Run the VM. `live`: commands from stdin; `ctl`: remote control (rustjar-ctl). With either,
/// or `realtime`, the game follows the wall clock. `on_tick(vm, now)` is called after every
/// time slice (for statistics).
pub fn run(
    vm: &mut Vm,
    opts: &Options,
    mut script: Vec<Scripted>,
    live: Option<&Receiver<Command>>,
    ctl: Option<&crate::control::Hub>,
    on_tick: &mut dyn FnMut(&Vm, u64),
) -> Result<Outcome, String> {
    use crate::control::{self, Cmd, Reply};
    script.sort_by_key(|s| s.at_ms);
    let mut pending: std::collections::VecDeque<Scripted> = script.into();
    let mut host = FrameHost { frame: Vec::new(), width: 0, height: 0, frames: 0, log: ctl.map(|h| h.log_sink()) };
    let mut now = 0u64;
    let mut next_shot = if opts.every_ms > 0 { opts.every_ms } else { u64::MAX };
    let mut shot_n = 0;
    let mut exited = false;
    let mut quit = false;
    let wall = std::time::Instant::now();
    // CPU limit: busy time spent in the VM within the current window.
    let (mut busy, mut window) = (std::time::Duration::ZERO, std::time::Instant::now());
    let mut next_mem_check = std::time::Instant::now();
    let realtime = opts.realtime || live.is_some() || ctl.is_some();
    // Changed at run time by the `cpu` command (e.g. more while someone watches).
    let mut cpu_limit = opts.cpu_limit;
    let mut clock = control::Clock::new();
    // Frames per second, measured over the last second.
    let (mut fps, mut fps_at, mut fps_frames) = (0.0f64, std::time::Instant::now(), 0u64);
    if let Some(h) = ctl {
        h.set_game(&opts.game);
    }
    'run: while now < opts.run_ms {
        // Work for remote commands (encoding frames for viewers above all) counts toward the CPU
        // limit like the game itself.
        let ctl_t0 = std::time::Instant::now();
        if let Some(hub) = ctl {
            for req in hub.poll() {
                let cmd = req.cmd.clone();
                if let Some(list) = control::inputs(&cmd) {
                    insert(&mut pending, now, list);
                    req.answer(Reply::ok(""));
                    continue;
                }
                let frame = control::Frame { argb: &host.frame, width: host.width, height: host.height, seq: host.frames };
                if let Some(r) = control::execute_common(vm, Some(frame), &cmd, &req.data) {
                    req.answer(r);
                    continue;
                }
                let r = match cmd {
                    Cmd::Info => Reply::ok(control::info_lines(vm, &opts.game, &clock, fps)),
                    Cmd::SaveState(path) => Reply::from(
                        path.map(std::path::PathBuf::from)
                            .map_or_else(|| crate::savestate::new_state_path(&opts.game), Ok)
                            .and_then(|p| crate::savestate::save(vm, &p).map(|_| format!("saved {}", p.display()))),
                    ),
                    Cmd::LoadState(path) => {
                        let p = path.map(std::path::PathBuf::from).or_else(|| crate::savestate::list_states(&opts.game).into_iter().next());
                        match p {
                            None => Reply::err("no save state"),
                            Some(p) => match crate::savestate::load(vm, &p) {
                                Ok(()) => {
                                    clock.set_now(vm.now_ms());
                                    now = vm.now_ms();
                                    pending.clear();
                                    Reply::ok(format!("loaded {}", p.display()))
                                }
                                Err(e) => Reply::err(e),
                            },
                        }
                    }
                    Cmd::Pause => {
                        clock.pause();
                        Reply::ok("paused")
                    }
                    Cmd::Resume => {
                        clock.resume();
                        Reply::ok("running")
                    }
                    Cmd::Speed(x) => {
                        clock.set_speed(x);
                        Reply::ok(format!("speed {x}"))
                    }
                    Cmd::CpuLimit(pct) => {
                        cpu_limit = (pct > 0.0).then(|| (pct / 100.0).clamp(0.01, 64.0));
                        busy = std::time::Duration::ZERO;
                        window = std::time::Instant::now();
                        Reply::ok(if pct > 0.0 { format!("cpu limit {pct}%") } else { "no cpu limit".to_string() })
                    }
                    Cmd::Quit => {
                        req.answer(Reply::ok("bye"));
                        quit = true;
                        break 'run;
                    }
                    Cmd::Open(_) | Cmd::Restart => Reply::err("not available in rustjar-server: start another run"),
                    _ => Reply::err("unsupported"),
                };
                req.answer(r);
            }
        }
        busy += ctl_t0.elapsed();
        if let Some(rx) = live {
            while let Ok(cmd) = rx.try_recv() {
                match cmd {
                    Command::Inputs(list) => insert(&mut pending, now, list),
                    Command::Shot(path) => match host.save(&path) {
                        Ok(()) => eprintln!("[shot] saved {path}"),
                        Err(e) => eprintln!("[shot] {path}: {e}"),
                    },
                    Command::SaveState(path) => match crate::savestate::save(vm, std::path::Path::new(&path)) {
                        Ok(()) => eprintln!("[state] saved {path}"),
                        Err(e) => eprintln!("[state] {path}: {e}"),
                    },
                    Command::LoadState(path) => match crate::savestate::load(vm, std::path::Path::new(&path)) {
                        Ok(()) => {
                            // The run's time jumps to the saved time.
                            eprintln!("[state] loaded {path}");
                            clock.set_now(vm.now_ms());
                            now = vm.now_ms();
                            pending.clear();
                        }
                        Err(e) => eprintln!("[state] {path}: {e}"),
                    },
                    Command::Quit => {
                        quit = true;
                        break 'run;
                    }
                }
            }
        }
        while pending.front().is_some_and(|s| s.at_ms <= now) {
            vm.input(pending.pop_front().unwrap().input);
        }
        if clock.paused() {
            std::thread::sleep(std::time::Duration::from_millis(10));
            continue;
        }
        if let Some(max) = opts.max_memory_kb {
            if std::time::Instant::now() >= next_mem_check {
                next_mem_check = std::time::Instant::now() + std::time::Duration::from_secs(2);
                if let Some(kb) = control::memory_kb().filter(|&kb| kb > max) {
                    return Err(format!("memory limit: the emulator uses {} MB, the limit is {} MB", kb / 1024, max / 1024));
                }
            }
        }
        let t0 = std::time::Instant::now();
        let wake = vm.run_until(now, &mut host).map_err(|e| format!("vm error at {now} ms: {e}"))?;
        if let (Some(limit), true) = (cpu_limit, realtime) {
            busy += t0.elapsed();
            let span = window.elapsed();
            // Sleep off what was used above the share, then start a new window now and then.
            let allowed = span.mul_f64(limit);
            if busy > allowed {
                std::thread::sleep((busy - allowed).div_f64(limit).min(std::time::Duration::from_millis(200)));
            }
            if span > std::time::Duration::from_secs(2) {
                busy = std::time::Duration::ZERO;
                window = std::time::Instant::now();
            }
        }
        if fps_at.elapsed().as_millis() >= 1000 {
            fps = (host.frames - fps_frames) as f64 / fps_at.elapsed().as_secs_f64();
            fps_frames = host.frames;
            fps_at = std::time::Instant::now();
        }
        if now >= next_shot && !host.frame.is_empty() {
            if let Some(out) = &opts.out {
                shot_n += 1;
                host.save(&numbered(out, shot_n))?;
            }
            next_shot += opts.every_ms;
        }
        on_tick(vm, now);
        let next_input = pending.front().map(|s| s.at_ms).unwrap_or(u64::MAX);
        let target = match wake {
            Wake::Exited => {
                exited = true;
                break;
            }
            Wake::At(t) => t,
            Wake::OnInput => u64::MAX,
        };
        let target = target.min(next_input).min(next_shot).min(opts.run_ms);
        if realtime {
            // Sleep until the target, but poll often: sockets and commands arrive meanwhile.
            let cur = clock.now();
            if target > cur {
                let d = std::time::Duration::from_millis(clock.real_ms(target - cur).min(10));
                // A command (a viewer asking for the next frame, an input) ends the wait early.
                match ctl {
                    Some(hub) => hub.wait(d),
                    None => std::thread::sleep(d),
                }
            }
            now = clock.now();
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
    if let Some(out) = &opts.out {
        host.save(out)?;
    }
    Ok(Outcome { ms: now, frames: host.frames, exited, quit })
}

fn numbered(out: &str, n: u32) -> String {
    match out.rsplit_once('.') {
        Some((stem, ext)) => format!("{stem}_{n:03}.{ext}"),
        None => format!("{out}_{n:03}"),
    }
}
