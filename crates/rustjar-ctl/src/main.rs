//! rustjar-ctl: drive running rustJar emulators (the window or rustjar-server --ctl) from the
//! command line, scripts and bots, like adb for Android emulators.

use std::io::{BufRead, Write};
use std::path::Path;

use j2me_host::control::{list_instances, Client, Instance, HELP};

fn usage() -> ! {
    eprintln!(
        "usage: rustjar-ctl devices
       rustjar-ctl [-s DEVICE] <command> [args]
       rustjar-ctl [-s DEVICE] screencap FILE.png      (- for stdout)
       rustjar-ctl [-s DEVICE] rms pull NAME FILE | rms push NAME FILE
       rustjar-ctl [-s DEVICE] logcat                  follow the game's console output
       rustjar-ctl [-s DEVICE] shell [SCRIPT]          commands from stdin or a file, one per
                                                       line; also: wait MS, echo TEXT, # comment
DEVICE: the number shown by `devices`, a pid, or part of the game name (default: the only one)

{HELP}"
    );
    std::process::exit(2);
}

fn fail(msg: impl std::fmt::Display) -> ! {
    eprintln!("error: {msg}");
    std::process::exit(1)
}

fn pick(sel: Option<&str>) -> Instance {
    let all = list_instances();
    if all.is_empty() {
        fail("no rustJar emulator is running (start the window, or rustjar-server run --ctl)");
    }
    let Some(sel) = sel else {
        if all.len() == 1 {
            return all[0].clone();
        }
        fail(format!("{} emulators are running: choose one with -s (see `rustjar-ctl devices`)", all.len()));
    };
    if let Ok(n) = sel.parse::<usize>() {
        if (1..=all.len()).contains(&n) {
            return all[n - 1].clone();
        }
        if let Some(i) = all.iter().find(|i| i.pid as usize == n) {
            return i.clone();
        }
    }
    let low = sel.to_lowercase();
    let found: Vec<&Instance> = all.iter().filter(|i| i.game.to_lowercase().contains(&low)).collect();
    match found[..] {
        [one] => one.clone(),
        [] => fail(format!("no emulator matches {sel:?}")),
        _ => fail(format!("{sel:?} matches {} emulators; use the number or the pid", found.len())),
    }
}

fn text(b: Vec<u8>) -> String {
    String::from_utf8_lossy(&b).into_owned()
}

/// Run one command line; prints what it returns. True when it printed a line.
fn run_line(c: &mut Client, line: &str) -> Result<bool, String> {
    let words: Vec<&str> = line.split_whitespace().collect();
    match words.as_slice() {
        ["screencap", file] => {
            let png = c.call("screencap", None)?;
            if *file == "-" {
                std::io::stdout().write_all(&png).map_err(|e| e.to_string())?;
            } else {
                std::fs::write(file, png).map_err(|e| format!("{file}: {e}"))?;
            }
            Ok(false)
        }
        ["rms", "pull", name @ .., file] if !name.is_empty() => {
            let data = c.call(&format!("rms pull {}", name.join(" ")), None)?;
            std::fs::write(file, &data).map_err(|e| format!("{file}: {e}"))?;
            println!("{} bytes", data.len());
            Ok(true)
        }
        ["rms", "push", name @ .., file] if !name.is_empty() => {
            let data = std::fs::read(file).map_err(|e| format!("{file}: {e}"))?;
            println!("{}", text(c.call(&format!("rms push {}", name.join(" ")), Some(&data))?));
            Ok(true)
        }
        _ => {
            let out = text(c.call(line, None)?);
            if !out.is_empty() {
                println!("{}", out.trim_end());
            }
            Ok(!out.is_empty())
        }
    }
}

fn logcat(c: &mut Client) -> ! {
    let mut seq = 0u64;
    loop {
        let out = text(c.call(&format!("logs {seq}"), None).unwrap_or_else(|e| fail(e)));
        let (next, lines) = out.split_once('\n').unwrap_or((&out, ""));
        // The first answer holds the recent history; show it too.
        if !lines.is_empty() {
            print!("{lines}");
            let _ = std::io::stdout().flush();
        }
        seq = next.trim().parse().unwrap_or(seq);
        std::thread::sleep(std::time::Duration::from_millis(200));
    }
}

/// `cmd   # note` -> `cmd`. A comment starts at a `#` with blanks on both sides, so `key #`
/// still presses the pound key; `type` and `echo` keep their text as it is.
fn strip_comment(line: &str) -> &str {
    if line.starts_with("type ") || line.starts_with("echo ") {
        return line;
    }
    let b = line.as_bytes();
    for i in 1..b.len().saturating_sub(1) {
        if b[i] == b'#' && b[i - 1].is_ascii_whitespace() && b[i + 1].is_ascii_whitespace() {
            return line[..i].trim_end();
        }
    }
    line
}

/// Commands from a script file, or from stdin for another program: then every command
/// answers exactly one line (`OK` when it has nothing to say, `ERR ...` on failure) so the
/// caller can read one line per command.
fn shell(c: &mut Client, input: Box<dyn BufRead>, piped: bool) {
    for line in input.lines() {
        let Ok(line) = line else { break };
        let line = strip_comment(line.trim());
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some(ms) = line.strip_prefix("wait ") {
            std::thread::sleep(std::time::Duration::from_millis(ms.trim().parse().unwrap_or(0)));
            if piped {
                println!("OK");
                let _ = std::io::stdout().flush();
            }
            continue;
        }
        if let Some(t) = line.strip_prefix("echo ") {
            println!("{t}");
            continue;
        }
        match run_line(c, line) {
            Ok(false) if piped => println!("OK"),
            Ok(_) => {}
            Err(e) => println!("ERR {e}"),
        }
        let _ = std::io::stdout().flush();
    }
}

fn main() {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let mut sel = None;
    if args.first().map(String::as_str) == Some("-s") {
        if args.len() < 2 {
            usage();
        }
        sel = Some(args[1].clone());
        args.drain(..2);
    }
    match args.first().map(String::as_str) {
        None | Some("help" | "-h" | "--help") => usage(),
        Some("devices") => {
            let all = list_instances();
            if all.is_empty() {
                println!("(no emulator running)");
            }
            for (i, inst) in all.iter().enumerate() {
                let game = if inst.game.is_empty() { "(no game)" } else { &inst.game };
                println!("{}\tpid {}\t{}\t{}", i + 1, inst.pid, inst.kind, game);
            }
            return;
        }
        _ => {}
    }
    let inst = pick(sel.as_deref());
    let mut c = Client::connect(&inst).unwrap_or_else(|e| fail(e));
    match args[0].as_str() {
        "logcat" => logcat(&mut c),
        "shell" => {
            let piped = args.get(1).is_none();
            let input: Box<dyn BufRead> = match args.get(1) {
                Some(f) => Box::new(std::io::BufReader::new(std::fs::File::open(Path::new(f)).unwrap_or_else(|e| fail(format!("{f}: {e}"))))),
                None => Box::new(std::io::BufReader::new(std::io::stdin())),
            };
            shell(&mut c, input, piped);
        }
        _ => {
            let line = args.join(" ");
            if let Err(e) = run_line(&mut c, &line) {
                fail(e);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::strip_comment;

    #[test]
    fn comments() {
        assert_eq!(strip_comment("tap 120 305        # nút Chơi"), "tap 120 305");
        assert_eq!(strip_comment("key #"), "key #");
        assert_eq!(strip_comment("key # pound"), "key");
        assert_eq!(strip_comment("key pound # bấm #"), "key pound");
        assert_eq!(strip_comment("type a # b"), "type a # b");
        assert_eq!(strip_comment("echo xin # chào"), "echo xin # chào");
        assert_eq!(strip_comment("info"), "info");
    }
}
