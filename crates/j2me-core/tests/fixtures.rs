//! Runs the compiled Java programs in tests/fixtures and compares their output
//! with the output of a real JVM (`*.expected`, produced by tools/compile-fixtures.sh).

use std::path::PathBuf;

use j2me_core::{keys, ClassSource, ConsoleStream, Host, Input, NetStatus, Platform, Vm, VmConfig, Wake};

struct Dir(PathBuf);

impl ClassSource for Dir {
    fn read(&self, path: &str) -> Option<Vec<u8>> {
        std::fs::read(self.0.join(path)).ok()
    }
}

#[derive(Default)]
struct Capture {
    out: String,
    err: String,
    frame: Vec<u32>,
    frames: u32,
}

impl Host for Capture {
    fn console(&mut self, stream: ConsoleStream, text: &str) {
        match stream {
            ConsoleStream::Out => self.out.push_str(text),
            ConsoleStream::Err => self.err.push_str(text),
        }
    }
    fn frame(&mut self, argb: &[u32], _w: u32, _h: u32) {
        self.frame = argb.to_vec();
        self.frames += 1;
    }
}

fn fixtures() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests").join("fixtures")
}

fn run(main: &str) -> Capture {
    run_vm(main, VmConfig { slice_insns: 10_000, ..VmConfig::default() }).1
}

/// Runs to completion with a virtual clock: 1 ms per time slice, and jumps ahead to the next
/// wake-up time when every thread sleeps.
fn run_vm(main: &str, config: VmConfig) -> (Vm, Capture) {
    let mut vm = Vm::new(Box::new(Dir(fixtures())), config);
    vm.start_main(main).expect("start");
    let mut host = Capture::default();
    let mut now = 0;
    for _ in 0..1_000_000 {
        match vm.run_until(now, &mut host).expect("vm error") {
            Wake::Exited => return (vm, host),
            Wake::At(t) => now = t.max(now + 1),
            Wake::OnInput => panic!("deadlock: every thread waits forever
{}", host.err),
        }
    }
    panic!("program did not finish");
}

fn assert_matches_jvm(main: &str, out: &Capture) {
    let want = expected(main);
    for (i, (got, exp)) in out.out.lines().zip(want.lines()).enumerate() {
        assert_eq!(got, exp, "line {}", i + 1);
    }
    assert_eq!(out.out.lines().count(), want.lines().count(), "line count
{}", out.out);
}

fn expected(main: &str) -> String {
    std::fs::read_to_string(fixtures().join(format!("{main}.expected")))
        .expect("expected output (run tools/compile-fixtures.sh)")
        .replace("\r\n", "\n")
}

#[test]
fn enum_runtime_matches_jvm() {
    let out = run("EnumRuntime");
    assert_eq!(out.err, "");
    assert_matches_jvm("EnumRuntime", &out);
}

#[test]
fn offline_runtime_matches_jvm() {
    let out = run("OfflineRuntime");
    assert_eq!(out.err, "");
    assert_matches_jvm("OfflineRuntime", &out);
}

#[test]
fn hello_world() {
    let out = run("HelloWorld");
    assert_eq!(out.out, "Hello World\n");
    assert_eq!(out.err, "");
}

#[test]
fn basics_match_real_jvm() {
    let out = run("Basics");
    let want = expected("Basics");
    for (i, (got, exp)) in out.out.lines().zip(want.lines()).enumerate() {
        assert_eq!(got, exp, "line {}", i + 1);
    }
    assert_eq!(out.out.lines().count(), want.lines().count(), "line count");
    assert_eq!(out.err, "");
}

#[test]
fn threads_match_real_jvm() {
    let out = run("Threads");
    assert_matches_jvm("Threads", &out);
    assert_eq!(out.err, "Uncaught exception: java.lang.IllegalStateException: in thread
");
}

#[test]
fn library_matches_real_jvm() {
    let out = run("Library");
    assert_matches_jvm("Library", &out);
    assert_eq!(out.err, "");
}

#[test]
fn fields_match_real_jvm() {
    let out = run("Fields");
    assert_matches_jvm("Fields", &out);
    assert_eq!(out.err, "");
}

#[test]
fn gc_keeps_heap_small() {
    // 20000 iterations allocate about 90 MB in total; the live set is tiny.
    let config = VmConfig { gc_min_bytes: 1 << 20, ..VmConfig::default() };
    let (vm, out) = run_vm("GcStress", config);
    assert_matches_jvm("GcStress", &out);
    let stats = vm.stats();
    assert!(stats.gc_count > 10, "gc ran {} times", stats.gc_count);
    assert!(stats.heap_bytes < 2 << 20, "heap {} bytes", stats.heap_bytes);
}

#[test]
fn weak_references_are_cleared_by_gc() {
    let config = VmConfig { gc_min_bytes: 64 << 10, slice_insns: 5_000, ..VmConfig::default() };
    let (_, out) = run_vm("WeakRefs", config);
    assert_matches_jvm("WeakRefs", &out);
}

#[test]
fn all_programs_survive_constant_gc() {
    // Collect after every few KB so the GC runs at many different points of each program.
    for main in ["Basics", "Threads", "Library", "GcStress", "Fields", "WeakRefs"] {
        // Also drop all decoded code not on a stack after every slice, so methods are re-read from
        // their class files over and over.
        let config = VmConfig {
            gc_min_bytes: 1 << 10,
            slice_insns: 5_000,
            quantum_insns: 700,
            code_evict_secs: Some(0),
            ..VmConfig::default()
        };
        let (vm, out) = run_vm(main, config);
        assert_matches_jvm(main, &out);
        assert!(vm.stats().gc_count > 0, "{main}: no GC ran");
    }
}

#[test]
fn programs_continue_after_save_and_load_state() {
    // Every few time slices: save, throw the VM away, load the state into a fresh VM and go on.
    // Threads switch often (small quantum) so saves land in every kind of place: inside
    // monitors, waits, sleeps, joins and class initializers.
    for main in ["Basics", "Threads", "Library", "GcStress", "Fields"] {
        let config = || VmConfig { slice_insns: 1_000, quantum_insns: 300, gc_min_bytes: 64 << 10, ..VmConfig::default() };
        let mut vm = Vm::new(Box::new(Dir(fixtures())), config());
        vm.start_main(main).expect("start");
        let mut host = Capture::default();
        let (mut now, mut slices, mut reloads) = (0, 0u32, 0u32);
        loop {
            match vm.run_until(now, &mut host).expect("vm error") {
                Wake::Exited => break,
                Wake::At(t) => now = t.max(now + 1),
                Wake::OnInput => panic!("{main}: deadlock after {reloads} reloads
{}", host.err),
            }
            slices += 1;
            if slices % 3 == 0 {
                let data = vm.save_state().expect("save");
                vm = Vm::new(Box::new(Dir(fixtures())), config());
                vm.load_state(&data).expect("load");
                reloads += 1;
            }
            assert!(slices < 1_000_000, "{main}: did not finish");
        }
        assert!(reloads > 3, "{main}: only {reloads} reloads");
        assert_matches_jvm(main, &host);
        eprintln!("{main}: {reloads} reloads");
    }
}

#[test]
fn midlet_continues_after_load_state() {
    // A MIDlet with RMS, events and painting: save after start, then load into a fresh VM.
    let config = || VmConfig { screen_width: 64, screen_height: 48, app_properties: vec![("Test-Prop".into(), "hello".into())], ..VmConfig::default() };
    let mut vm = Vm::new(Box::new(Dir(fixtures())), config());
    vm.start_midlet(Some("MidletTest")).expect("start");
    let mut host = Capture::default();
    let mut now = 0;
    assert_eq!(run_until_idle(&mut vm, &mut host, &mut now), Wake::OnInput, "{}", host.err);
    let data = vm.save_state().expect("save");
    let mut vm2 = Vm::new(Box::new(Dir(fixtures())), config());
    vm2.load_state(&data).expect("load");
    // The same input gives the same output in both.
    let mut host2 = Capture::default();
    let mut now2 = now;
    for (v, h, n) in [(&mut vm, &mut host, &mut now), (&mut vm2, &mut host2, &mut now2)] {
        h.out.clear();
        v.input(Input::KeyPressed(keys::UP));
        v.input(Input::PointerPressed(5, 6));
        assert_eq!(run_until_idle(v, h, n), Wake::OnInput, "{}", h.err);
    }
    assert_eq!(host.out, host2.out);
    assert!(host2.out.contains("rms 1 3 1"), "{}", host2.out);
    assert_eq!(host.frame, host2.frame);
}

#[test]
fn uncaught_exception_is_reported() {
    let out = run("Uncaught");
    assert_eq!(out.out, "before\n");
    assert_eq!(out.err, "Uncaught exception: java.lang.IllegalStateException: boom\n");
}

#[test]
fn missing_class_is_an_error_not_a_panic() {
    let mut vm = Vm::new(Box::new(Dir(fixtures())), VmConfig::default());
    assert!(vm.start_main("DoesNotExist").is_err());
}

/// Run a MIDlet on a virtual clock until every thread waits for input (or it exits).
fn run_until_idle(vm: &mut Vm, host: &mut Capture, now: &mut u64) -> Wake {
    for _ in 0..100_000 {
        match vm.run_until(*now, host).expect("vm error") {
            Wake::At(t) => *now = t.max(*now + 1),
            w => return w,
        }
    }
    panic!("MIDlet never became idle");
}

#[test]
fn midlet_draws_and_handles_events() {
    let config = VmConfig {
        screen_width: 64,
        screen_height: 48,
        app_properties: vec![("Test-Prop".into(), "hello".into())],
        ..VmConfig::default()
    };
    let mut vm = Vm::new(Box::new(Dir(fixtures())), config);
    vm.start_midlet(Some("MidletTest")).expect("start");
    let mut host = Capture::default();
    let mut now = 0;
    assert_eq!(run_until_idle(&mut vm, &mut host, &mut now), Wake::OnInput, "{}", host.err);
    assert_eq!(host.out, "startApp hello
paint 64x48
");
    let px = |x: usize, y: usize| host.frame[y * 64 + x] & 0xFF_FFFF;
    assert_eq!(px(0, 0), 0xFF0000);
    assert_eq!(px(12, 12), 0x00FF00);
    // Rotated region: 4 wide, 2 high.
    assert_eq!((px(20, 20), px(23, 21), px(24, 20), px(20, 22)), (0x0000FF, 0x0000FF, 0xFF0000, 0xFF0000));
    // Clip
    assert_eq!((px(30, 30), px(33, 33), px(29, 30), px(34, 33)), (0xFFFFFF, 0xFFFFFF, 0xFF0000, 0xFF0000));

    host.out.clear();
    vm.input(Input::KeyPressed(keys::UP));
    vm.input(Input::KeyPressed(b'5' as i32));
    vm.input(Input::PointerPressed(5, 6));
    assert_eq!(run_until_idle(&mut vm, &mut host, &mut now), Wake::OnInput, "{}", host.err);
    assert_eq!(host.out, "key -1 action 1
key 53 action 8
pointer 5,6
rms 1 3 1
");

    // The TextBox: type, delete one char, then the OK soft key.
    host.out.clear();
    for c in "abcx".encode_utf16() {
        vm.input(Input::Char(c));
    }
    vm.input(Input::Char(8));
    vm.input(Input::KeyPressed(keys::SOFT_LEFT));
    assert_eq!(run_until_idle(&mut vm, &mut host, &mut now), Wake::Exited, "{}", host.err);
    assert_eq!(host.out, "command OK text abc
");
    assert_eq!(host.err, "");
}

#[test]
fn game_api_matches_reference() {
    // GameTest.expected follows the MIDP 2.0 specification and its reference implementation
    // (MicroEmulator 2.0.4 differs: it moves the reference pixel when the transform changes and
    // does not rotate sprite bounds).
    let mut vm = Vm::new(Box::new(Dir(fixtures())), VmConfig::default());
    vm.start_midlet(Some("GameTest")).expect("start");
    let mut host = Capture::default();
    let mut now = 0;
    run_until_idle(&mut vm, &mut host, &mut now);
    assert_eq!(host.err, "");
    let want = expected("GameTest");
    for (i, (got, exp)) in host.out.lines().zip(want.lines()).enumerate() {
        assert_eq!(got, exp, "line {}", i + 1);
    }
    assert_eq!(host.out.lines().count(), want.lines().count(), "line count
{}", host.out);
}

#[test]
fn game_canvas_buffers_and_key_states() {
    let config = VmConfig { screen_width: 20, screen_height: 10, ..VmConfig::default() };
    let mut vm = Vm::new(Box::new(Dir(fixtures())), config);
    vm.start_midlet(Some("GameCanvasTest")).expect("start");
    let mut host = Capture::default();
    let mut now = 0;
    assert_eq!(run_until_idle(&mut vm, &mut host, &mut now), Wake::OnInput, "{}", host.err);
    assert_eq!(host.out, "drawn
");
    let px = |host: &Capture, x: usize, y: usize| host.frame[y * 20 + x] & 0xFF_FFFF;
    // Left half flushed (red with a green box), right half still the initial white paint.
    assert_eq!((px(&host, 0, 0), px(&host, 3, 4), px(&host, 9, 9), px(&host, 15, 5)), (0xFF0000, 0x00FF00, 0xFF0000, 0xFFFFFF));

    // Game keys only change the key states (events suppressed); other keys still arrive.
    host.out.clear();
    vm.input(Input::KeyPressed(keys::UP));
    vm.input(Input::KeyPressed(b'#' as i32));
    vm.input(Input::KeyReleased(keys::UP));
    vm.input(Input::KeyReleased(b'#' as i32));
    vm.input(Input::KeyPressed(b'#' as i32));
    vm.input(Input::KeyPressed(keys::FIRE));
    vm.input(Input::KeyPressed(b'*' as i32));
    assert_eq!(run_until_idle(&mut vm, &mut host, &mut now), Wake::OnInput, "{}", host.err);
    // UP held (2); then nothing (UP released, latch read); then FIRE held (256).
    assert_eq!(host.out, "pressed 35 states 2
released 35
pressed 35 states 0
pressed 42 states 256
");
}

/// A network with one HTTP server, answering like the Python server the expected output was
/// first checked against.
#[derive(Default)]
struct FakeHttp {
    conns: std::collections::HashMap<i32, (Vec<u8>, std::collections::VecDeque<u8>, NetStatus)>,
    next: i32,
}

impl FakeHttp {
    fn respond(req: &[u8]) -> Option<Vec<u8>> {
        let text = String::from_utf8_lossy(req).to_string();
        let head_end = text.find("\r\n\r\n")?;
        let head = &text[..head_end];
        let header = |name: &str| {
            head.lines().find_map(|l| l.split_once(':').filter(|(k, _)| k.eq_ignore_ascii_case(name)).map(|(_, v)| v.trim().to_string()))
        };
        let body_len: usize = header("Content-Length").and_then(|v| v.parse().ok()).unwrap_or(0);
        if req.len() < head_end + 4 + body_len {
            return None;
        }
        let body = &text[head_end + 4..head_end + 4 + body_len];
        let mut first = head.lines().next()?.split(' ');
        let (method, path) = (first.next()?, first.next()?);
        let ok = |code: &str, headers: &str, body: &str| format!("HTTP/1.1 {code}\r\nServer: test\r\n{headers}\r\n{body}").into_bytes();
        Some(match (method, path) {
            ("HEAD", _) => ok("200 OK", "Content-Length: 5\r\nContent-Type: text/plain\r\n", ""),
            ("GET", p) if p.starts_with("/hello") => {
                let b = format!("hi {p} host={}", header("Host").unwrap_or_default());
                ok("200 OK", &format!("Content-Type: text/plain\r\nContent-Length: {}\r\nLast-Modified: Sun, 06 Nov 1994 08:49:37 GMT\r\n", b.len()), &b)
            }
            ("GET", "/chunked") => {
                let x = "x".repeat(300);
                let chunks: String = ["abc", "defgh", &x].iter().map(|c| format!("{:x}\r\n{c}\r\n", c.len())).collect();
                ok("200 OK", "Transfer-Encoding: chunked\r\n", &(chunks + "0\r\n\r\n"))
            }
            ("POST", _) => {
                let b = format!("got {body} ua={}", header("User-Agent").unwrap_or_default());
                ok("201 Created", &format!("Content-Length: {}\r\n", b.len()), &b)
            }
            _ => ok("404 Nope", "Content-Length: 0\r\n", ""),
        })
    }
}

impl Platform for FakeHttp {
    fn rms_load(&mut self, _: &str) -> Option<Vec<u8>> {
        None
    }
    fn rms_save(&mut self, _: &str, _: Option<&[u8]>) {}
    fn rms_list(&mut self) -> Vec<String> {
        Vec::new()
    }
    fn net_open(&mut self, _host: &str, port: u16) -> i32 {
        self.next += 1;
        let st = if port == 1 { NetStatus::Error } else { NetStatus::Open };
        self.conns.insert(self.next, (Vec::new(), Default::default(), st));
        self.next
    }
    fn net_status(&mut self, h: i32) -> NetStatus {
        self.conns.get(&h).map_or(NetStatus::Error, |c| c.2)
    }
    fn net_available(&mut self, h: i32) -> usize {
        self.conns.get(&h).map_or(0, |c| c.1.len())
    }
    fn net_read(&mut self, h: i32, buf: &mut [u8]) -> usize {
        let Some(c) = self.conns.get_mut(&h) else { return 0 };
        let n = buf.len().min(c.1.len());
        for (i, b) in c.1.drain(..n).enumerate() {
            buf[i] = b;
        }
        n
    }
    fn net_write(&mut self, h: i32, data: &[u8]) -> bool {
        let Some(c) = self.conns.get_mut(&h) else { return false };
        c.0.extend_from_slice(data);
        if c.2 == NetStatus::Open {
            if let Some(r) = FakeHttp::respond(&c.0) {
                c.1.extend(r);
                // "Connection: close": the server hangs up after the response.
                c.2 = NetStatus::Closed;
            }
        }
        true
    }
    fn net_close(&mut self, h: i32) {
        self.conns.remove(&h);
    }
}

#[test]
fn http_connection_works() {
    let config = VmConfig { app_properties: vec![("Port".into(), "18765".into())], ..VmConfig::default() };
    let mut vm = Vm::new(Box::new(Dir(fixtures())), config);
    vm.set_platform(Box::new(FakeHttp::default()));
    vm.start_midlet(Some("HttpTest")).expect("start");
    let mut host = Capture::default();
    let mut now = 0;
    for _ in 0..50 {
        run_until_idle(&mut vm, &mut host, &mut now);
        if host.out.contains("done") {
            break;
        }
        now += 10;
    }
    assert_eq!(host.err, "");
    assert_eq!(
        host.out,
        "host 127.0.0.1 port 18765 file /hello query x=1&y=2 ref frag
code 200 OK type text/plain len 38 lm 784111777000
body hi /hello?x=1&y=2 host=127.0.0.1:18765
chunked 308 abcdefgh key0 Server
post 201 got payload=42 ua=Test/1.0
404 404 Nope body ''
head 200 len 5 body ''
late setRequestMethod: request already sent
https: javax.microedition.io.ConnectionNotFoundException
refused: java.io.IOException
done
"
    );
}

#[test]
fn releases_go_to_the_screen_that_got_the_press() {
    let config = VmConfig { screen_width: 100, screen_height: 100, ..VmConfig::default() };
    let mut vm = Vm::new(Box::new(Dir(fixtures())), config);
    vm.start_midlet(Some("SoftKeyTest")).expect("start");
    let mut host = Capture::default();
    let mut now = 0;
    run_until_idle(&mut vm, &mut host, &mut now);
    // Tap OK on the text box's soft-key bar (bottom left): back to the canvas, which must not
    // see the release of that tap.
    vm.input(Input::PointerPressed(10, 95));
    run_until_idle(&mut vm, &mut host, &mut now);
    vm.input(Input::PointerReleased(10, 95));
    run_until_idle(&mut vm, &mut host, &mut now);
    // Same with the left soft key.
    vm.input(Input::KeyPressed(keys::SOFT_LEFT));
    run_until_idle(&mut vm, &mut host, &mut now);
    vm.input(Input::KeyReleased(keys::SOFT_LEFT));
    // A tap that starts on the canvas reaches it whole.
    vm.input(Input::PointerPressed(5, 6));
    vm.input(Input::PointerReleased(5, 6));
    assert_eq!(run_until_idle(&mut vm, &mut host, &mut now), Wake::OnInput, "{}", host.err);
    assert_eq!(host.out, "command OK
canvas key pressed -6
canvas key released -6
canvas pressed 5,6
canvas released 5,6
");
}

#[test]
fn compact_images_keep_every_pixel() {
    let mut vm = Vm::new(Box::new(Dir(fixtures())), VmConfig::default());
    vm.start_midlet(Some("ImageCompact")).expect("start");
    let mut host = Capture::default();
    let mut now = 0;
    run_until_idle(&mut vm, &mut host, &mut now);
    assert_eq!(host.err, "");
    assert_eq!(
        host.out,
        "100 colors getRGB true draw true region true
1000 colors getRGB true draw true region true
70000 colors getRGB true draw true region true
"
    );
}
