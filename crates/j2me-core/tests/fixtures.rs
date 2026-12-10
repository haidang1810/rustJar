//! Runs the compiled Java programs in tests/fixtures and compares their output
//! with the output of a real JVM (`*.expected`, produced by tools/compile-fixtures.sh).

use std::path::PathBuf;

use j2me_core::{keys, ClassSource, ConsoleStream, Host, Input, Vm, VmConfig, Wake};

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
fn all_programs_survive_constant_gc() {
    // Collect after every few KB so the GC runs at many different points of each program.
    for main in ["Basics", "Threads", "Library", "GcStress", "Fields"] {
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
