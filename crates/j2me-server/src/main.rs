//! rustjar-server: the rustJar emulator without a window or sound, for servers and automated testing.
//!
//! - `rustjar-server run [options] game.jar`: run a MIDlet, feed it scripted or stdin input, save
//!   frames as PNG.
//! - `rustjar-server compat [options] <jars or directories>`: run many jars, one process each, and
//!   write a compatibility table with a screenshot and a log per game.
//! - `rustjar-server analyze game.jar [--missing]`: APIs a jar uses that the emulator lacks.

use std::io::BufRead;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use j2me_core::{ClassSource, Vm, VmConfig};
use j2me_host::headless::{self, Command};
use j2me_host::{HostPlatform, RmsStore};

fn usage() -> ! {
    eprintln!(
        "usage: rustjar-server run [options] <game.jar>
         --size WxH        screen size (default 240x320)
         --paint-fps N     paint the screen at most N times per second (saves CPU when nobody
                           watches; screenshots are then up to 1/N s old)
         --draw none       skip the pixel work of screen drawing (screenshots become stale)
         --midlet <class>  MIDlet class (default: MIDlet-1 of the manifest)
         --ms N            stop after N ms (default: when the MIDlet exits)
         --shot out.png    save the last frame there (and periodic ones as out_001.png ...)
         --every N         save a frame every N ms
         --tap x,y@ms      tap the screen at a time (repeatable)
         --key code@ms     press a MIDP key code (repeatable)
         --type text@ms    type characters (repeatable)
         --realtime        follow the wall clock (network games); implied by --stdin
         --saves DIR       keep record stores in DIR (default: in memory, lost at exit)
         --ctl             allow remote control with rustjar-ctl (implies --realtime)
         --keep-alive      start the game again (same saves) when it crashes or exits;
                           stops only on quit
         --cpu-limit N     use at most N% of one CPU core (real-time runs)
         --max-heap MB     stop (or restart with --keep-alive) a game whose live data
                           grows above MB
         --max-memory MB   stop (or restart with --keep-alive) when the whole emulator
                           process uses more than MB of memory
         --stdin           read commands from stdin, one per line:
                             tap X Y | key CODE | type TEXT | shot FILE | save FILE | load FILE | quit
       rustjar-server compat [--ms N] [--out DIR] [--realtime] [--jobs N] <jar or directory>...
       rustjar-server analyze <game.jar> [--missing]"
    );
    std::process::exit(2);
}

fn fail(msg: impl std::fmt::Display) -> ! {
    eprintln!("error: {msg}");
    std::process::exit(1)
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("run") => run(&args[1..]),
        Some("compat") => compat(&args[1..]),
        Some("analyze") => analyze(&args[1..]),
        _ => usage(),
    }
}

fn run(args: &[String]) {
    let mut config = VmConfig { epoch_ms: j2me_host::epoch_ms(), ..VmConfig::default() };
    let (mut jar, mut midlet, mut out, mut saves) = (None, None, None, None);
    let (mut run_ms, mut every, mut realtime, mut stdin, mut ctl) = (u64::MAX, 0u64, false, false, false);
    let (mut keep_alive, mut cpu_limit, mut max_memory_kb) = (false, None, None);
    let mut script = Vec::new();
    let mut it = args.iter();
    while let Some(a) = it.next() {
        let mut val = || it.next().cloned().unwrap_or_else(|| usage());
        match a.as_str() {
            "--size" => {
                let v = val();
                let (w, h) = v.split_once('x').unwrap_or_else(|| usage());
                config.screen_width = w.parse().unwrap_or_else(|_| usage());
                config.screen_height = h.parse().unwrap_or_else(|_| usage());
            }
            "--midlet" => midlet = Some(val()),
            "--ms" => run_ms = val().parse().unwrap_or_else(|_| usage()),
            "--shot" => out = Some(val()),
            "--every" => every = val().parse().unwrap_or_else(|_| usage()),
            "--realtime" => realtime = true,
            "--stdin" => stdin = true,
            "--ctl" => ctl = true,
            "--keep-alive" => keep_alive = true,
            "--cpu-limit" => {
                let pct: f64 = val().trim_end_matches('%').parse().unwrap_or_else(|_| usage());
                cpu_limit = Some((pct / 100.0).clamp(0.01, 64.0));
            }
            "--max-memory" => max_memory_kb = Some(val().parse::<u64>().unwrap_or_else(|_| usage()) * 1024),
            "--max-heap" => config.max_heap_bytes = val().parse::<usize>().unwrap_or_else(|_| usage()) << 20,
            "--paint-fps" => {
                let fps: u64 = val().parse().unwrap_or_else(|_| usage());
                config.paint_interval_ms = 1000u64.checked_div(fps).unwrap_or(0);
            }
            "--draw" => config.skip_screen_pixels = val() == "none",
            "--saves" => saves = Some(PathBuf::from(val())),
            "--tap" | "--key" | "--type" => {
                let v = val();
                let spec = match a.as_str() {
                    "--key" => format!("key:{v}"),
                    "--type" => format!("text:{v}"),
                    _ => v,
                };
                script.extend(headless::parse_script(&spec).unwrap_or_else(|e| fail(e)));
            }
            s if s.starts_with("--") => usage(),
            _ => jar = Some(PathBuf::from(a)),
        }
    }
    let jar_path = jar.unwrap_or_else(|| usage());
    let game = jar_path.file_stem().and_then(|s| s.to_str()).unwrap_or("game").to_string();
    let rx = stdin.then(spawn_stdin_reader);
    let mut hub: Option<j2me_host::control::Hub> = None;
    // Restarts in the last hour, for the back-off.
    let mut restarts: Vec<std::time::Instant> = Vec::new();
    let mut ran_once = false;
    loop {
        let started = start_game(&jar_path, midlet.as_deref(), config.clone(), saves.as_deref());
        // A jar that never starts is not worth retrying.
        if let (Err(e), false) = (&started, ran_once) {
            fail(e);
        }
        ran_once = true;
        let result = started.and_then(|(mut vm, waker)| {
            if ctl && hub.is_none() {
                hub = Some(j2me_host::control::Hub::start("server", waker).map_err(|e| format!("control: {e}"))?);
            }
            let opts = headless::Options { run_ms, out: out.clone(), every_ms: every, realtime, game: game.clone(), cpu_limit, max_memory_kb };
            headless::run(&mut vm, &opts, std::mem::take(&mut script), rx.as_ref(), hub.as_ref(), &mut |_, _| {})
        });
        let why = match result {
            Ok(o) if o.quit => return,
            Ok(o) if o.exited => "the game exited".to_string(),
            Ok(_) => return, // --ms elapsed
            Err(e) => e,
        };
        log(&why);
        if !keep_alive {
            if why == "the game exited" {
                return;
            }
            fail(why);
        }
        // Back off when it keeps failing: 2 s, doubling up to 5 minutes with many restarts.
        restarts.retain(|t| t.elapsed() < std::time::Duration::from_secs(3600));
        restarts.push(std::time::Instant::now());
        let delay = std::time::Duration::from_secs((2u64 << restarts.len().min(8).saturating_sub(1)).min(300));
        log(&format!("restarting in {} s (restart {} in the last hour)", delay.as_secs(), restarts.len()));
        // Wait, but keep answering remote commands meanwhile.
        let until = std::time::Instant::now() + delay;
        while std::time::Instant::now() < until {
            for req in hub.as_ref().map(|h| h.poll()).unwrap_or_default() {
                use j2me_host::control::{Cmd, Reply};
                let left = until.saturating_duration_since(std::time::Instant::now()).as_secs();
                match req.cmd {
                    Cmd::Quit => {
                        req.answer(Reply::ok("bye"));
                        return;
                    }
                    Cmd::Info => req.answer(Reply::ok(format!("game={game}
restarting_in_s={left}
last_error={why}
"))),
                    _ => req.answer(Reply::err(format!("the game is restarting (in {left} s) after: {why}"))),
                }
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
    }
}

/// A line on stderr with the date and time.
fn log(msg: &str) {
    eprintln!("[{}] {msg}", j2me_host::savestate::local_stamp());
}

/// Open the jar and start the MIDlet; the VM and the waker of its platform.
fn start_game(jar_path: &Path, midlet: Option<&str>, mut config: VmConfig, saves: Option<&Path>) -> Result<(Vm, j2me_host::Waker), String> {
    let jar = j2me_host::open_jar(jar_path)?;
    let midlet = match midlet {
        Some(m) => Some(m.to_string()),
        None => j2me_host::pick_midlet(&jar)?,
    };
    config.epoch_ms = j2me_host::epoch_ms();
    let mut vm = Vm::new(Box::new(jar), config);
    let store = match saves {
        Some(dir) => RmsStore::in_dir(dir.to_path_buf()),
        None => RmsStore::in_memory(),
    };
    let platform = HostPlatform::new(store);
    let waker = platform.waker();
    vm.set_platform(Box::new(platform));
    vm.start_midlet(midlet.as_deref()).map_err(|e| e.to_string())?;
    Ok((vm, waker))
}

/// Commands from stdin, one per line.
fn spawn_stdin_reader() -> std::sync::mpsc::Receiver<Command> {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        for line in std::io::stdin().lock().lines() {
            let Ok(line) = line else { break };
            let line = line.trim();
            let (cmd, rest) = line.split_once(' ').unwrap_or((line, ""));
            let parsed = match cmd {
                "" => continue,
                "tap" => headless::parse_inputs(&rest.replace(' ', ",")).map(Command::Inputs),
                "key" => headless::parse_inputs(&format!("key:{rest}")).map(Command::Inputs),
                "type" => headless::parse_inputs(&format!("text:{rest}")).map(Command::Inputs),
                "shot" if !rest.is_empty() => Ok(Command::Shot(rest.to_string())),
                "save" if !rest.is_empty() => Ok(Command::SaveState(rest.to_string())),
                "load" if !rest.is_empty() => Ok(Command::LoadState(rest.to_string())),
                "quit" | "exit" => Ok(Command::Quit),
                _ => Err(format!("unknown command {line:?}")),
            };
            match parsed {
                Ok(c) => {
                    let quit = matches!(c, Command::Quit);
                    if tx.send(c).is_err() || quit {
                        break;
                    }
                }
                Err(e) => eprintln!("[stdin] {e}"),
            }
        }
        // End of input: stop the run.
        let _ = tx.send(Command::Quit);
    });
    rx
}

fn analyze(args: &[String]) {
    let path = args.first().unwrap_or_else(|| usage());
    let jar = j2me_host::open_jar(Path::new(path)).unwrap_or_else(|e| fail(e));
    let mut names: Vec<String> = jar.names().filter(|n| n.ends_with(".class")).map(String::from).collect();
    names.sort();
    let report = j2me_core::analyze(&jar, &names);
    print!("{}", report.to_text(args.get(1).is_some_and(|s| s == "--missing")));
}

/// One game's line in the compatibility table.
struct Row {
    game: String,
    name: String,
    status: String,
    frames: u64,
    exceptions: usize,
    missing: usize,
    seconds: f64,
}

fn compat(args: &[String]) {
    let (mut run_ms, mut out, mut realtime, mut jobs) = (15_000u64, PathBuf::from("compat"), false, 1usize);
    let mut inputs = Vec::new();
    let mut it = args.iter();
    while let Some(a) = it.next() {
        let mut val = || it.next().cloned().unwrap_or_else(|| usage());
        match a.as_str() {
            "--ms" => run_ms = val().parse().unwrap_or_else(|_| usage()),
            "--out" => out = PathBuf::from(val()),
            "--realtime" => realtime = true,
            "--jobs" => jobs = val().parse::<usize>().unwrap_or_else(|_| usage()).max(1),
            s if s.starts_with("--") => usage(),
            _ => inputs.push(PathBuf::from(a)),
        }
    }
    let mut jars = Vec::new();
    for p in inputs {
        if p.is_dir() {
            let Ok(rd) = std::fs::read_dir(&p) else { continue };
            let mut found: Vec<PathBuf> =
                rd.filter_map(|e| e.ok()).map(|e| e.path()).filter(|f| f.extension().is_some_and(|x| x.eq_ignore_ascii_case("jar"))).collect();
            found.sort();
            jars.extend(found);
        } else {
            jars.push(p);
        }
    }
    if jars.is_empty() {
        fail("no jar files given");
    }
    std::fs::create_dir_all(&out).unwrap_or_else(|e| fail(format!("{}: {e}", out.display())));
    let exe = std::env::current_exe().unwrap_or_else(|e| fail(e));
    // Wall-clock limit per game: virtual time usually runs far faster than real time, but a
    // game stuck in a busy loop must not stall the whole batch.
    let limit = Duration::from_millis(if realtime { run_ms + 15_000 } else { (run_ms * 4).max(30_000) });

    let queue = std::sync::Mutex::new(jars.iter().enumerate().collect::<Vec<_>>());
    let rows = std::sync::Mutex::new(Vec::new());
    std::thread::scope(|s| {
        for _ in 0..jobs.min(jars.len()) {
            s.spawn(|| loop {
                let Some((i, jar)) = queue.lock().unwrap().pop() else { break };
                let row = test_one(&exe, jar, &out, run_ms, realtime, limit);
                eprintln!("[compat] {:<40} {:<10} {} frames, {} exceptions, {} missing APIs", row.game, row.status, row.frames, row.exceptions, row.missing);
                rows.lock().unwrap().push((i, row));
            });
        }
    });
    let mut rows = rows.into_inner().unwrap();
    rows.sort_by_key(|r| r.0);
    let rows: Vec<Row> = rows.into_iter().map(|r| r.1).collect();
    write_reports(&out, &rows, run_ms).unwrap_or_else(|e| fail(e));
    let ok = rows.iter().filter(|r| r.status == "ok").count();
    eprintln!("[compat] {ok}/{} ok; report in {}", rows.len(), out.join("report.md").display());
}

fn test_one(exe: &Path, jar: &Path, out: &Path, run_ms: u64, realtime: bool, limit: Duration) -> Row {
    let game = jar.file_stem().and_then(|s| s.to_str()).unwrap_or("game").to_string();
    let mut row = Row { game: game.clone(), name: String::new(), status: String::new(), frames: 0, exceptions: 0, missing: 0, seconds: 0.0 };
    match j2me_host::open_jar(jar) {
        Ok(j) => {
            if let Some(m) = j.read("META-INF/MANIFEST.MF") {
                row.name = String::from_utf8_lossy(&m)
                    .lines()
                    .find_map(|l| l.strip_prefix("MIDlet-Name:").map(|v| v.trim().to_string()))
                    .unwrap_or_default();
            }
            let mut names: Vec<String> = j.names().filter(|n| n.ends_with(".class")).map(String::from).collect();
            names.sort();
            row.missing = j2me_core::analyze(&j, &names).coverage().1;
        }
        Err(e) => {
            row.status = "bad jar".into();
            let _ = std::fs::write(out.join(format!("{game}.log")), e);
            return row;
        }
    }
    let shot = out.join(format!("{game}.png"));
    let log_path = out.join(format!("{game}.log"));
    let log = std::fs::File::create(&log_path);
    let mut cmd = std::process::Command::new(exe);
    cmd.arg("run").arg("--ms").arg(run_ms.to_string()).arg("--shot").arg(&shot);
    if realtime {
        cmd.arg("--realtime");
    }
    cmd.arg(jar).stdin(std::process::Stdio::null());
    if let Ok(f) = log {
        if let Ok(f2) = f.try_clone() {
            cmd.stdout(f).stderr(f2);
        }
    }
    let start = Instant::now();
    let status = match cmd.spawn() {
        Ok(mut child) => loop {
            match child.try_wait() {
                Ok(Some(st)) => break Some(st),
                Ok(None) if start.elapsed() > limit => {
                    let _ = child.kill();
                    let _ = child.wait();
                    break None;
                }
                Ok(None) => std::thread::sleep(Duration::from_millis(50)),
                Err(_) => break None,
            }
        },
        Err(e) => {
            row.status = format!("spawn: {e}");
            return row;
        }
    };
    row.seconds = start.elapsed().as_secs_f64();
    let text = std::fs::read_to_string(&log_path).unwrap_or_default();
    row.exceptions = text.lines().filter(|l| l.starts_with("Uncaught exception")).count();
    row.frames = text
        .lines()
        .rev()
        .find_map(|l| l.strip_prefix("[shot] ").and_then(|r| r.split(", ").nth(1)).and_then(|f| f.split(' ').next()?.parse().ok()))
        .unwrap_or(0);
    row.status = match status {
        None => "timeout".into(),
        Some(st) if st.success() && row.frames > 0 => "ok".into(),
        Some(_) if text.contains("no frame was painted") => "no frame".into(),
        Some(_) if text.contains("vm error") => "vm error".into(),
        Some(_) if text.contains("error:") => "error".into(),
        Some(st) => format!("exit {}", st.code().unwrap_or(-1)),
    };
    row
}

fn write_reports(out: &Path, rows: &[Row], run_ms: u64) -> Result<(), String> {
    let mut md = format!(
        "# Compatibility\n\nEach game ran {} s of virtual time without input. `missing` counts the library members the \
         game references that the emulator does not provide (not all of them are called).\n\n\
         | Game | MIDlet-Name | Status | Frames | Uncaught exceptions | Missing APIs | Time (s) | Screenshot |\n\
         |---|---|---|---|---|---|---|---|\n",
        run_ms / 1000
    );
    let mut csv = String::from("game,name,status,frames,exceptions,missing,seconds\n");
    for r in rows {
        let shot = if r.frames > 0 { format!("![]({}.png)", r.game.replace(' ', "%20")) } else { String::new() };
        md.push_str(&format!(
            "| {} | {} | {} | {} | {} | {} | {:.1} | {} |\n",
            r.game, r.name, r.status, r.frames, r.exceptions, r.missing, r.seconds, shot
        ));
        let q = |s: &str| format!("\"{}\"", s.replace('"', "\"\""));
        csv.push_str(&format!("{},{},{},{},{},{},{:.1}\n", q(&r.game), q(&r.name), q(&r.status), r.frames, r.exceptions, r.missing, r.seconds));
    }
    std::fs::write(out.join("report.md"), md).map_err(|e| e.to_string())?;
    std::fs::write(out.join("report.csv"), csv).map_err(|e| e.to_string())
}
