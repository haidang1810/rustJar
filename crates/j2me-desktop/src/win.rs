//! The Win32 window: game screen (scaled, nearest neighbour) above a small virtual keypad.
//! Plain FFI, no dependencies. Input goes to the VM as MIDP events; the loop sleeps on a
//! high-resolution waitable timer until the VM's next deadline or the next window message.

#![allow(clippy::upper_case_acronyms, non_snake_case)]

use std::cell::RefCell;
use std::ffi::c_void;
use std::ptr::{null, null_mut};
use std::time::Instant;

use j2me_core::{keys, ConsoleStream, Host, Input, Vm, Wake};

type HWND = isize;
type HDC = isize;
type HANDLE = isize;

#[repr(C)]
struct WNDCLASSEXW {
    cbSize: u32,
    style: u32,
    lpfnWndProc: unsafe extern "system" fn(HWND, u32, usize, isize) -> isize,
    cbClsExtra: i32,
    cbWndExtra: i32,
    hInstance: isize,
    hIcon: isize,
    hCursor: isize,
    hbrBackground: isize,
    lpszMenuName: *const u16,
    lpszClassName: *const u16,
    hIconSm: isize,
}

#[repr(C)]
#[derive(Default, Clone, Copy)]
pub(crate) struct POINT {
    pub x: i32,
    pub y: i32,
}

#[repr(C)]
struct MSG {
    hwnd: HWND,
    message: u32,
    wParam: usize,
    lParam: isize,
    time: u32,
    pt: POINT,
    lPrivate: u32,
}

#[repr(C)]
#[derive(Default, Clone, Copy)]
struct RECT {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}

#[repr(C)]
struct PAINTSTRUCT {
    hdc: HDC,
    fErase: i32,
    rcPaint: RECT,
    fRestore: i32,
    fIncUpdate: i32,
    rgbReserved: [u8; 32],
}

#[repr(C)]
#[derive(Default)]
pub(crate) struct BITMAPINFOHEADER {
    pub biSize: u32,
    pub biWidth: i32,
    pub biHeight: i32,
    pub biPlanes: u16,
    pub biBitCount: u16,
    pub biCompression: u32,
    pub biSizeImage: u32,
    pub biXPelsPerMeter: i32,
    pub biYPelsPerMeter: i32,
    pub biClrUsed: u32,
    pub biClrImportant: u32,
}

#[link(name = "user32")]
extern "system" {
    fn RegisterClassExW(c: *const WNDCLASSEXW) -> u16;
    fn CreateWindowExW(
        ex: u32,
        class: *const u16,
        title: *const u16,
        style: u32,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        parent: HWND,
        menu: isize,
        inst: isize,
        param: *mut c_void,
    ) -> HWND;
    fn DefWindowProcW(h: HWND, m: u32, w: usize, l: isize) -> isize;
    fn PeekMessageW(msg: *mut MSG, h: HWND, min: u32, max: u32, remove: u32) -> i32;
    fn TranslateMessage(msg: *const MSG) -> i32;
    fn DispatchMessageW(msg: *const MSG) -> isize;
    fn MsgWaitForMultipleObjects(n: u32, handles: *const HANDLE, all: i32, ms: u32, mask: u32) -> u32;
    fn LoadCursorW(inst: isize, name: *const u16) -> isize;
    fn LoadIconW(inst: isize, name: *const u16) -> isize;
    fn AdjustWindowRect(r: *mut RECT, style: u32, menu: i32) -> i32;
    fn BeginPaint(h: HWND, ps: *mut PAINTSTRUCT) -> HDC;
    fn EndPaint(h: HWND, ps: *const PAINTSTRUCT) -> i32;
    fn InvalidateRect(h: HWND, r: *const RECT, erase: i32) -> i32;
    fn FillRect(dc: HDC, r: *const RECT, brush: isize) -> i32;
    fn DrawTextW(dc: HDC, text: *const u16, n: i32, r: *mut RECT, format: u32) -> i32;
    fn SetCapture(h: HWND) -> HWND;
    fn ReleaseCapture() -> i32;
    fn PostQuitMessage(code: i32);
    fn DestroyWindow(h: HWND) -> i32;
    fn SetProcessDPIAware() -> i32;
    fn GetKeyState(vk: i32) -> i16;
    fn SetWindowsHookExW(id: i32, f: unsafe extern "system" fn(i32, usize, isize) -> isize, inst: isize, tid: u32) -> isize;
    fn UnhookWindowsHookEx(h: isize) -> i32;
    fn CallNextHookEx(h: isize, code: i32, w: usize, l: isize) -> isize;
    fn GetForegroundWindow() -> HWND;
    fn GetAsyncKeyState(vk: i32) -> i16;
    fn ToUnicode(vk: u32, scan: u32, state: *const u8, buf: *mut u16, n: i32, flags: u32) -> i32;
    fn SetWindowTextW(h: HWND, text: *const u16) -> i32;
    fn GetSystemMetrics(i: i32) -> i32;
    fn OpenClipboard(h: HWND) -> i32;
    fn CloseClipboard() -> i32;
    fn GetClipboardData(format: u32) -> HANDLE;
}

#[link(name = "gdi32")]
extern "system" {
    fn StretchDIBits(
        dc: HDC,
        xd: i32,
        yd: i32,
        wd: i32,
        hd: i32,
        xs: i32,
        ys: i32,
        ws: i32,
        hs: i32,
        bits: *const c_void,
        info: *const BITMAPINFOHEADER,
        usage: u32,
        rop: u32,
    ) -> i32;
    fn SetStretchBltMode(dc: HDC, mode: i32) -> i32;
    fn CreateSolidBrush(color: u32) -> isize;
    fn DeleteObject(o: isize) -> i32;
    fn SetBkMode(dc: HDC, mode: i32) -> i32;
    fn SetTextColor(dc: HDC, color: u32) -> u32;
    fn SelectObject(dc: HDC, o: isize) -> isize;
    pub(crate) fn CreateFontW(
        h: i32,
        w: i32,
        esc: i32,
        orient: i32,
        weight: i32,
        italic: u32,
        underline: u32,
        strike: u32,
        charset: u32,
        out_prec: u32,
        clip_prec: u32,
        quality: u32,
        pitch: u32,
        face: *const u16,
    ) -> isize;
}

#[link(name = "kernel32")]
extern "system" {
    fn GetModuleHandleW(name: *const u16) -> isize;
    fn GlobalLock(h: HANDLE) -> *const u16;
    fn GlobalUnlock(h: HANDLE) -> i32;
    fn CreateWaitableTimerExW(attr: *const c_void, name: *const u16, flags: u32, access: u32) -> HANDLE;
    fn SetWaitableTimer(t: HANDLE, due: *const i64, period: i32, f: *const c_void, a: *const c_void, resume: i32) -> i32;
}

const WM_DESTROY: u32 = 0x0002;
const WM_PAINT: u32 = 0x000F;
const WM_CLOSE: u32 = 0x0010;
const WM_ERASEBKGND: u32 = 0x0014;
const WM_KEYDOWN: u32 = 0x0100;
const WM_KEYUP: u32 = 0x0101;
const WM_CHAR: u32 = 0x0102;
const WM_SYSKEYDOWN: u32 = 0x0104;
const WM_SYSKEYUP: u32 = 0x0105;
const WM_MOUSEMOVE: u32 = 0x0200;
const WM_LBUTTONDOWN: u32 = 0x0201;
const WM_LBUTTONUP: u32 = 0x0202;
const WM_QUIT: u32 = 0x0012;
const WM_ACTIVATE: u32 = 0x0006;
const INFINITE: u32 = 0xFFFF_FFFF;
const QS_ALLINPUT: u32 = 0x04FF;
const WS_STYLE: u32 = 0x00C0_0000 | 0x0008_0000 | 0x0002_0000; // caption, sysmenu, minimize
const WS_VISIBLE: u32 = 0x1000_0000;

pub(crate) fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn rgb(r: u8, g: u8, b: u8) -> u32 {
    r as u32 | (g as u32) << 8 | (b as u32) << 16
}

// ---------------------------------------------------------------- keypad

struct Key {
    label: &'static str,
    code: i32,
}

const KEY_ROWS: usize = 3;
const KEY_COLS: usize = 5;
const KEY_H: i32 = 34;
const KEYPAD: [Key; KEY_ROWS * KEY_COLS] = [
    Key { label: "Trái", code: keys::SOFT_LEFT },
    Key { label: "1", code: b'1' as i32 },
    Key { label: "▲", code: keys::UP },
    Key { label: "3", code: b'3' as i32 },
    Key { label: "Phải", code: keys::SOFT_RIGHT },
    Key { label: "*", code: keys::STAR },
    Key { label: "◀", code: keys::LEFT },
    Key { label: "OK", code: keys::FIRE },
    Key { label: "▶", code: keys::RIGHT },
    Key { label: "#", code: keys::POUND },
    Key { label: "7", code: b'7' as i32 },
    Key { label: "0", code: b'0' as i32 },
    Key { label: "▼", code: keys::DOWN },
    Key { label: "9", code: b'9' as i32 },
    Key { label: "C", code: keys::CLEAR },
];

// ---------------------------------------------------------------- window state

struct State {
    hwnd: HWND,
    /// Screen size in game pixels and the display scale.
    sw: i32,
    sh: i32,
    scale: i32,
    pixels: Vec<u32>,
    inputs: Vec<Input>,
    /// Text pasted with Ctrl+V / Shift+Insert, typed into the game as characters.
    pasted: String,
    /// Accept keys typed by other programs, i.e. Vietnamese input methods such as Unikey (F12).
    /// Off by default: a phone gets raw keys, and Telex would turn "vcxj" into accented letters.
    vietnamese: bool,
    /// Keys held down (for repeat detection in the keyboard hook).
    held_vks: Vec<u32>,
    title: String,
    /// Keypad button held with the mouse.
    held_key: Option<usize>,
    /// The left button went down on the game screen.
    dragging: bool,
    close_requested: bool,
    ui_font: isize,
}

impl State {
    fn screen_rect(&self) -> RECT {
        RECT { left: 0, top: 0, right: self.sw * self.scale, bottom: self.sh * self.scale }
    }

    fn key_rect(&self, i: usize) -> RECT {
        let w = self.sw * self.scale;
        let (row, col) = ((i / KEY_COLS) as i32, (i % KEY_COLS) as i32);
        let top = self.sh * self.scale + 4 + row * KEY_H;
        let (l, r) = (w * col / KEY_COLS as i32, w * (col + 1) / KEY_COLS as i32);
        RECT { left: l + 3, top: top + 2, right: r - 3, bottom: top + KEY_H - 2 }
    }

    fn client_height(&self) -> i32 {
        self.sh * self.scale + 4 + KEY_ROWS as i32 * KEY_H + 4
    }

    fn key_at(&self, x: i32, y: i32) -> Option<usize> {
        (0..KEYPAD.len()).find(|&i| {
            let r = self.key_rect(i);
            x >= r.left && x < r.right && y >= r.top && y < r.bottom
        })
    }

    fn to_game(&self, x: i32, y: i32) -> (i32, i32) {
        ((x / self.scale).clamp(0, self.sw - 1), (y / self.scale).clamp(0, self.sh - 1))
    }
}

thread_local! {
    static STATE: RefCell<Option<State>> = const { RefCell::new(None) };
}

fn with_state<R>(f: impl FnOnce(&mut State) -> R) -> Option<R> {
    STATE.with(|s| s.try_borrow_mut().ok().and_then(|mut s| s.as_mut().map(f)))
}

fn lparam_xy(l: isize) -> (i32, i32) {
    ((l & 0xFFFF) as i16 as i32, ((l >> 16) & 0xFFFF) as i16 as i32)
}

/// MIDP key code for a virtual key.
fn map_vk(vk: usize) -> Option<i32> {
    let shift = unsafe { GetAsyncKeyState(0x10) } < 0;
    Some(match vk {
        0x26 => keys::UP,
        0x28 => keys::DOWN,
        0x25 => keys::LEFT,
        0x27 => keys::RIGHT,
        0x0D => keys::FIRE,         // Enter
        0x20 => b' ' as i32,        // Space: its character code, like MicroEmulator
        0x70 => keys::SOFT_LEFT,    // F1
        0x71 | 0x1B => keys::SOFT_RIGHT, // F2, Esc
        0x2E => keys::CLEAR,        // Delete
        0x30..=0x39 if !shift => vk as i32, // '0'..'9'
        0x60..=0x69 => (vk - 0x60) as i32 + b'0' as i32, // numpad digits
        0x6A => keys::STAR,         // numpad *
        0x6F => keys::POUND,        // numpad /
        _ => return None,
    })
}

unsafe extern "system" fn wndproc(h: HWND, msg: u32, w: usize, l: isize) -> isize {
    match msg {
        WM_PAINT => {
            let mut ps: PAINTSTRUCT = std::mem::zeroed();
            let dc = BeginPaint(h, &mut ps);
            with_state(|s| paint(s, dc));
            EndPaint(h, &ps);
            0
        }
        WM_ERASEBKGND => 1,
        WM_LBUTTONDOWN => {
            let (x, y) = lparam_xy(l);
            with_state(|s| {
                let r = s.screen_rect();
                if y < r.bottom {
                    let (gx, gy) = s.to_game(x, y);
                    s.inputs.push(Input::PointerPressed(gx, gy));
                    s.dragging = true;
                } else if let Some(k) = s.key_at(x, y) {
                    s.inputs.push(Input::KeyPressed(KEYPAD[k].code));
                    s.held_key = Some(k);
                    let kr = s.key_rect(k);
                    InvalidateRect(s.hwnd, &kr, 0);
                }
            });
            SetCapture(h);
            0
        }
        WM_MOUSEMOVE => {
            let (x, y) = lparam_xy(l);
            with_state(|s| {
                if s.dragging {
                    let (gx, gy) = s.to_game(x, y);
                    s.inputs.push(Input::PointerDragged(gx, gy));
                }
            });
            0
        }
        WM_LBUTTONUP => {
            let (x, y) = lparam_xy(l);
            with_state(|s| {
                if s.dragging {
                    let (gx, gy) = s.to_game(x, y);
                    s.inputs.push(Input::PointerReleased(gx, gy));
                    s.dragging = false;
                }
                if let Some(k) = s.held_key.take() {
                    s.inputs.push(Input::KeyReleased(KEYPAD[k].code));
                    let kr = s.key_rect(k);
                    InvalidateRect(s.hwnd, &kr, 0);
                }
            });
            ReleaseCapture();
            0
        }
        WM_KEYDOWN | WM_SYSKEYDOWN => {
            // Raw mode: the keyboard hook already handled the key (see keyboard_hook).
            if !with_state(|s| s.vietnamese).unwrap_or(false) {
                return if msg == WM_SYSKEYDOWN { DefWindowProcW(h, msg, w, l) } else { 0 };
            }
            if w == 0x7B {
                toggle_vietnamese();
                return 0;
            }
            let ctrl = GetKeyState(0x11) < 0;
            let shift = GetKeyState(0x10) < 0;
            if (ctrl && w == 0x56) || (shift && w == 0x2D) {
                // Ctrl+V or Shift+Insert
                if let Some(text) = clipboard_text(h) {
                    with_state(|s| s.pasted.push_str(&text));
                }
                return 0;
            }
            if let Some(code) = map_vk(w) {
                let repeat = l & (1 << 30) != 0;
                with_state(|s| s.inputs.push(if repeat { Input::KeyRepeated(code) } else { Input::KeyPressed(code) }));
                return 0;
            }
            DefWindowProcW(h, msg, w, l)
        }
        WM_KEYUP | WM_SYSKEYUP => {
            if !with_state(|s| s.vietnamese).unwrap_or(false) {
                return if msg == WM_SYSKEYUP { DefWindowProcW(h, msg, w, l) } else { 0 };
            }
            if let Some(code) = map_vk(w) {
                with_state(|s| s.inputs.push(Input::KeyReleased(code)));
                return 0;
            }
            DefWindowProcW(h, msg, w, l)
        }
        WM_CHAR => {
            let c = w as u16;
            with_state(|s| {
                if !s.vietnamese {
                    return; // raw mode: characters come from the keyboard hook
                }
                s.inputs.push(Input::Char(c));
                // '*' and '#' have no virtual key of their own.
                if c == b'*' as u16 || c == b'#' as u16 {
                    s.inputs.push(Input::KeyPressed(c as i32));
                    s.inputs.push(Input::KeyReleased(c as i32));
                }
            });
            0
        }
        WM_ACTIVATE => {
            // Losing focus releases a held pointer so the game does not see a stuck press.
            if w & 0xFFFF == 0 {
                with_state(|s| {
                    if let Some(k) = s.held_key.take() {
                        s.inputs.push(Input::KeyReleased(KEYPAD[k].code));
                    }
                });
            }
            DefWindowProcW(h, msg, w, l)
        }
        WM_CLOSE => {
            with_state(|s| s.close_requested = true);
            0
        }
        WM_DESTROY => {
            PostQuitMessage(0);
            0
        }
        _ => DefWindowProcW(h, msg, w, l),
    }
}

/// Unicode text on the clipboard, if any.
unsafe fn clipboard_text(h: HWND) -> Option<String> {
    if OpenClipboard(h) == 0 {
        return None;
    }
    let data = GetClipboardData(13); // CF_UNICODETEXT
    let mut out = None;
    if data != 0 {
        let p = GlobalLock(data);
        if !p.is_null() {
            let mut n = 0;
            while *p.add(n) != 0 && n < 1 << 20 {
                n += 1;
            }
            out = Some(String::from_utf16_lossy(std::slice::from_raw_parts(p, n)));
            GlobalUnlock(data);
        }
    }
    CloseClipboard();
    out
}

// ---- raw keyboard input ----
//
// Input methods such as Unikey rewrite typing (Telex turns "vcxj" into accented letters, and they
// may swallow a key and send it again). A phone gets raw keys, so by default the window reads the
// keyboard through a low-level hook, which runs before those programs, uses only physical key
// events (not LLKHF_INJECTED ones) and ignores the window messages. F12 switches to Vietnamese
// typing, which uses the normal (input-method processed) messages instead.

#[repr(C)]
struct KbdLlHook {
    vk: u32,
    scan: u32,
    flags: u32,
    time: u32,
    extra: usize,
}

unsafe fn toggle_vietnamese() {
    with_state(|s| {
        s.vietnamese = !s.vietnamese;
        s.held_vks.clear();
        let t = if s.vietnamese { format!("{} [gõ tiếng Việt]", s.title) } else { s.title.clone() };
        SetWindowTextW(s.hwnd, wide(&t).as_ptr());
    });
}

/// The character a physical key produces with the current Shift / Caps Lock state.
unsafe fn key_char(vk: u32, scan: u32) -> Option<u16> {
    let mut state = [0u8; 256];
    let down = |k: i32| GetAsyncKeyState(k) < 0;
    if down(0x10) {
        state[0x10] = 0x80;
    }
    if down(0x11) || down(0x12) {
        return None; // Ctrl / Alt combinations are not typing
    }
    if GetKeyState(0x14) & 1 != 0 {
        state[0x14] = 0x01; // Caps Lock on
    }
    let mut buf = [0u16; 4];
    // Flag 4: do not change the keyboard state (dead keys).
    let n = ToUnicode(vk, scan, state.as_ptr(), buf.as_mut_ptr(), 4, 4);
    (n == 1).then_some(buf[0])
}

unsafe extern "system" fn keyboard_hook(code: i32, w: usize, l: isize) -> isize {
    let k = &*(l as *const KbdLlHook);
    let msg = w as u32;
    let injected = k.flags & 0x10 != 0;
    if code >= 0 && !injected {
        with_state(|s| {
            if s.vietnamese || GetForegroundWindow() != s.hwnd {
                return;
            }
            let vk = k.vk;
            if msg == WM_KEYDOWN || msg == WM_SYSKEYDOWN {
                let repeat = s.held_vks.contains(&vk);
                if !repeat {
                    s.held_vks.push(vk);
                }
                if vk == 0x7B {
                    if !repeat {
                        s.vietnamese = true;
                        s.held_vks.clear();
                        let t = format!("{} [gõ tiếng Việt]", s.title);
                        SetWindowTextW(s.hwnd, wide(&t).as_ptr());
                    }
                    return;
                }
                let ctrl = GetAsyncKeyState(0x11) < 0;
                let shift = GetAsyncKeyState(0x10) < 0;
                if (ctrl && vk == 0x56) || (shift && vk == 0x2D) {
                    if !repeat {
                        if let Some(text) = clipboard_text(s.hwnd) {
                            s.pasted.push_str(&text);
                        }
                    }
                    return;
                }
                if let Some(code) = map_vk(vk as usize) {
                    s.inputs.push(if repeat { Input::KeyRepeated(code) } else { Input::KeyPressed(code) });
                }
                match vk {
                    0x08 => s.inputs.push(Input::Char(8)), // Backspace
                    0x0D | 0x1B | 0x09 => {}
                    _ => {
                        if let Some(c) = key_char(vk, k.scan) {
                            if c >= 0x20 {
                                s.inputs.push(Input::Char(c));
                                // '*' and '#' have no virtual key of their own.
                                if (c == b'*' as u16 || c == b'#' as u16) && map_vk(vk as usize).is_none() {
                                    s.inputs.push(Input::KeyPressed(c as i32));
                                    s.inputs.push(Input::KeyReleased(c as i32));
                                }
                            }
                        }
                    }
                }
            } else if msg == WM_KEYUP || msg == WM_SYSKEYUP {
                s.held_vks.retain(|&v| v != vk);
                if let Some(code) = map_vk(vk as usize) {
                    s.inputs.push(Input::KeyReleased(code));
                }
            }
        });
    }
    CallNextHookEx(0, code, w, l)
}

unsafe fn paint(s: &State, dc: HDC) {
    if !s.pixels.is_empty() {
        let bi = BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: s.sw,
            biHeight: -s.sh, // top-down
            biPlanes: 1,
            biBitCount: 32,
            ..Default::default()
        };
        SetStretchBltMode(dc, 3); // COLORONCOLOR: nearest neighbour
        StretchDIBits(
            dc,
            0,
            0,
            s.sw * s.scale,
            s.sh * s.scale,
            0,
            0,
            s.sw,
            s.sh,
            s.pixels.as_ptr() as *const c_void,
            &bi,
            0,
            0x00CC_0020,
        );
    } else {
        let b = CreateSolidBrush(0);
        FillRect(dc, &s.screen_rect(), b);
        DeleteObject(b);
    }
    // Keypad
    let w = s.sw * s.scale;
    let bg = CreateSolidBrush(rgb(0x20, 0x22, 0x26));
    let key_bg = CreateSolidBrush(rgb(0x3A, 0x3D, 0x44));
    let key_down = CreateSolidBrush(rgb(0x5A, 0x7F, 0xC0));
    FillRect(dc, &RECT { left: 0, top: s.sh * s.scale, right: w, bottom: s.client_height() }, bg);
    SetBkMode(dc, 1);
    SetTextColor(dc, rgb(0xE8, 0xE8, 0xE8));
    let old = SelectObject(dc, s.ui_font);
    for (i, k) in KEYPAD.iter().enumerate() {
        let mut r = s.key_rect(i);
        FillRect(dc, &r, if s.held_key == Some(i) { key_down } else { key_bg });
        let text: Vec<u16> = k.label.encode_utf16().collect();
        DrawTextW(dc, text.as_ptr(), text.len() as i32, &mut r, 0x1 | 0x4 | 0x20);
    }
    SelectObject(dc, old);
    DeleteObject(bg);
    DeleteObject(key_bg);
    DeleteObject(key_down);
}

struct WinHost;

impl Host for WinHost {
    fn console(&mut self, stream: ConsoleStream, text: &str) {
        j2me_host::print_console(stream, text);
    }
    fn frame(&mut self, argb: &[u32], width: u32, height: u32) {
        with_state(|s| {
            if width as i32 == s.sw && height as i32 == s.sh {
                s.pixels.clear();
                s.pixels.extend_from_slice(argb);
                let r = s.screen_rect();
                unsafe { InvalidateRect(s.hwnd, &r, 0) };
            }
        });
    }
}

/// Run the MIDlet in a window until it exits or the window is closed.
pub fn run(vm: &mut Vm, title: &str, sw: u32, sh: u32, scale: Option<u32>, net_event: isize) -> Result<(), String> {
    unsafe {
        SetProcessDPIAware();
        let (sw, sh) = (sw as i32, sh as i32);
        // Largest integer scale whose window fits on the screen.
        let scale = match scale {
            Some(s) => s.max(1) as i32,
            None => {
                let avail = GetSystemMetrics(1) - 120; // SM_CYSCREEN minus taskbar and title
                ((avail - KEY_ROWS as i32 * KEY_H) / sh).clamp(1, 4)
            }
        };
        let inst = GetModuleHandleW(null());
        let class = wide("j2me-emu");
        let wc = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            style: 0,
            lpfnWndProc: wndproc,
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: inst,
            hIcon: LoadIconW(0, 32512 as *const u16),
            hCursor: LoadCursorW(0, 32512 as *const u16),
            hbrBackground: 0,
            lpszMenuName: null(),
            lpszClassName: class.as_ptr(),
            hIconSm: 0,
        };
        if RegisterClassExW(&wc) == 0 {
            return Err("RegisterClassExW failed".into());
        }
        let ui_font = CreateFontW(-15 * scale.min(2) / 2 - 4, 0, 0, 0, 600, 0, 0, 0, 1, 0, 0, 5, 0, wide("Segoe UI").as_ptr());
        let mut state = State {
            hwnd: 0,
            sw,
            sh,
            scale,
            pixels: Vec::new(),
            inputs: Vec::new(),
            pasted: String::new(),
            held_key: None,
            dragging: false,
            close_requested: false,
            vietnamese: false,
            held_vks: Vec::new(),
            title: title.to_string(),
            ui_font,
        };
        let mut r = RECT { left: 0, top: 0, right: sw * scale, bottom: state.client_height() };
        AdjustWindowRect(&mut r, WS_STYLE, 0);
        let t = wide(title);
        let hwnd = CreateWindowExW(
            0,
            class.as_ptr(),
            t.as_ptr(),
            WS_STYLE | WS_VISIBLE,
            0x8000_0000u32 as i32,
            0x8000_0000u32 as i32,
            r.right - r.left,
            r.bottom - r.top,
            0,
            0,
            inst,
            null_mut(),
        );
        if hwnd == 0 {
            return Err("CreateWindowExW failed".into());
        }
        state.hwnd = hwnd;
        STATE.with(|s| *s.borrow_mut() = Some(state));

        // CREATE_WAITABLE_TIMER_HIGH_RESOLUTION (Windows 10 1803+): precise sleeps without
        // raising the system timer rate.
        let mut timer = CreateWaitableTimerExW(null(), null(), 0x2, 0x1F_0003);
        if timer == 0 {
            timer = CreateWaitableTimerExW(null(), null(), 0, 0x1F_0003);
        }

        let hook = SetWindowsHookExW(13 /* WH_KEYBOARD_LL */, keyboard_hook, inst, 0);
        let start = Instant::now();
        let mut host = WinHost;
        let mut close_deadline: Option<u64> = None;
        let mut msg: MSG = std::mem::zeroed();
        'main: loop {
            while PeekMessageW(&mut msg, 0, 0, 0, 1) != 0 {
                if msg.message == WM_QUIT {
                    break 'main;
                }
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            let now = start.elapsed().as_millis() as u64;
            let (inputs, pasted, close) = with_state(|s| {
                (std::mem::take(&mut s.inputs), std::mem::take(&mut s.pasted), std::mem::take(&mut s.close_requested))
            })
            .unwrap_or_default();
            for i in inputs {
                vm.input(i);
            }
            if !pasted.is_empty() {
                vm.input_text(&pasted);
            }
            if close && close_deadline.is_none() {
                // Let the MIDlet save its state in destroyApp, but do not wait forever.
                vm.input(Input::Destroy);
                close_deadline = Some(now + 1500);
            }
            if close_deadline.is_some_and(|d| now >= d) {
                break;
            }
            let wake = vm.run_until(now, &mut host).map_err(|e| format!("vm error: {e}"))?;
            let wait_ms = match wake {
                Wake::Exited => break,
                Wake::At(t) if t <= now => continue,
                Wake::At(t) => t - now,
                Wake::OnInput => u64::MAX,
            };
            let wait_ms = match close_deadline {
                Some(d) => wait_ms.min(d.saturating_sub(now)),
                None => wait_ms,
            };
            // Wake on window messages, socket news (net_event) or the VM's next deadline.
            let mut handles = [net_event, 0];
            let mut n = if net_event != 0 { 1 } else { 0 };
            let mut timeout = INFINITE;
            if wait_ms != u64::MAX {
                if timer != 0 {
                    let due: i64 = -(wait_ms as i64 * 10_000); // relative, 100 ns units
                    SetWaitableTimer(timer, &due, 0, null(), null(), 0);
                    handles[n] = timer;
                    n += 1;
                } else {
                    timeout = wait_ms as u32;
                }
            }
            MsgWaitForMultipleObjects(n as u32, if n > 0 { handles.as_ptr() } else { null() }, 0, timeout, QS_ALLINPUT);
        }
        if hook != 0 {
            UnhookWindowsHookEx(hook);
        }
        DestroyWindow(hwnd);
        STATE.with(|s| *s.borrow_mut() = None);
        DeleteObject(ui_font);
    }
    Ok(())
}
