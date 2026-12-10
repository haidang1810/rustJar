//! The Win32 window: a menu bar, the game screen (scaled to fit, aspect kept) and an optional
//! virtual keypad. Plain FFI, no dependencies. The window lives for the whole program; games
//! are opened, restarted or replaced inside it. Input goes to the VM as MIDP events; the loop
//! sleeps on a high-resolution waitable timer until the VM's next deadline or the next message.

#![allow(clippy::upper_case_acronyms, non_snake_case)]

use std::cell::RefCell;
use std::ffi::c_void;
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};
use std::time::Instant;

use j2me_core::{keys, ConsoleStream, Host, Input, Vm, Wake};

use j2me_host::control::{self, Clock, Cmd, Hub, LogSink, Reply};

use crate::settings::Settings;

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

#[repr(C)]
struct MINMAXINFO {
    reserved: POINT,
    max_size: POINT,
    max_position: POINT,
    min_track: POINT,
    max_track: POINT,
}

#[repr(C)]
struct OPENFILENAMEW {
    lStructSize: u32,
    hwndOwner: HWND,
    hInstance: isize,
    lpstrFilter: *const u16,
    lpstrCustomFilter: *mut u16,
    nMaxCustFilter: u32,
    nFilterIndex: u32,
    lpstrFile: *mut u16,
    nMaxFile: u32,
    lpstrFileTitle: *mut u16,
    nMaxFileTitle: u32,
    lpstrInitialDir: *const u16,
    lpstrTitle: *const u16,
    Flags: u32,
    nFileOffset: u16,
    nFileExtension: u16,
    lpstrDefExt: *const u16,
    lCustData: isize,
    lpfnHook: isize,
    lpTemplateName: *const u16,
    pvReserved: *mut c_void,
    dwReserved: u32,
    FlagsEx: u32,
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
    fn GetClientRect(h: HWND, r: *mut RECT) -> i32;
    fn GetWindowRect(h: HWND, r: *mut RECT) -> i32;
    fn SetWindowPos(h: HWND, after: HWND, x: i32, y: i32, cx: i32, cy: i32, flags: u32) -> i32;
    fn CreateMenu() -> isize;
    fn CreatePopupMenu() -> isize;
    fn AppendMenuW(menu: isize, flags: u32, id: usize, text: *const u16) -> i32;
    fn SetMenu(h: HWND, menu: isize) -> i32;
    fn DrawMenuBar(h: HWND) -> i32;
    fn DestroyMenu(menu: isize) -> i32;
    fn GetMenu(h: HWND) -> isize;
    fn MessageBoxW(h: HWND, text: *const u16, caption: *const u16, kind: u32) -> i32;
    fn IsIconic(h: HWND) -> i32;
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
    fn SetBrushOrgEx(dc: HDC, x: i32, y: i32, old: *mut POINT) -> i32;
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

#[link(name = "comdlg32")]
extern "system" {
    fn GetOpenFileNameW(ofn: *mut OPENFILENAMEW) -> i32;
    fn GetSaveFileNameW(ofn: *mut OPENFILENAMEW) -> i32;
}

#[link(name = "shell32")]
extern "system" {
    fn DragAcceptFiles(h: HWND, accept: i32);
    fn DragQueryFileW(drop: isize, i: u32, buf: *mut u16, n: u32) -> u32;
    fn DragFinish(drop: isize);
    fn ShellExecuteW(h: HWND, op: *const u16, file: *const u16, params: *const u16, dir: *const u16, show: i32) -> isize;
}

const WM_DESTROY: u32 = 0x0002;
const WM_SIZE: u32 = 0x0005;
const WM_ACTIVATE: u32 = 0x0006;
const WM_PAINT: u32 = 0x000F;
const WM_CLOSE: u32 = 0x0010;
const WM_QUIT: u32 = 0x0012;
const WM_ERASEBKGND: u32 = 0x0014;
const WM_GETMINMAXINFO: u32 = 0x0024;
const WM_KEYDOWN: u32 = 0x0100;
const WM_KEYUP: u32 = 0x0101;
const WM_CHAR: u32 = 0x0102;
const WM_SYSKEYDOWN: u32 = 0x0104;
const WM_SYSKEYUP: u32 = 0x0105;
const WM_COMMAND: u32 = 0x0111;
const WM_MOUSEMOVE: u32 = 0x0200;
const WM_LBUTTONDOWN: u32 = 0x0201;
const WM_LBUTTONUP: u32 = 0x0202;
const WM_DROPFILES: u32 = 0x0233;
const INFINITE: u32 = 0xFFFF_FFFF;
const QS_ALLINPUT: u32 = 0x04FF;
/// WS_OVERLAPPEDWINDOW: resizable, with minimize / maximize.
const WS_STYLE: u32 = 0x00CF_0000;
const WS_VISIBLE: u32 = 0x1000_0000;
const MF_STRING: u32 = 0;
const MF_GRAYED: u32 = 1;
const MF_CHECKED: u32 = 8;
const MF_POPUP: u32 = 0x10;
const MF_SEPARATOR: u32 = 0x800;

pub(crate) fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn rgb(r: u8, g: u8, b: u8) -> u32 {
    r as u32 | (g as u32) << 8 | (b as u32) << 16
}

// ---------------------------------------------------------------- menu

const ID_OPEN: usize = 1001;
const ID_RESTART: usize = 1002;
const ID_SAVE_STATE: usize = 1003;
const ID_EXIT: usize = 1005;
const ID_RECENT: usize = 1100; // + index
const ID_STATE_SLOT: usize = 1200; // + index into the game's save states, newest first
const ID_STATE_FOLDER: usize = 1006;
use j2me_host::savestate::{list_states, new_state_path, state_label, states_dir, MAX_STATES};
const ID_KEYPAD: usize = 2001;
const ID_VIETNAMESE: usize = 2002;
const ID_PAUSE: usize = 2003;
const ID_SPEED: usize = 2300; // + index into SPEEDS
const SPEEDS: [f64; 5] = [0.5, 1.0, 2.0, 4.0, 8.0];
const ID_SCREEN: usize = 2100; // + index into SCREENS
const ID_ZOOM: usize = 2200; // + factor

const SCREENS: [(u32, u32); 7] = [(128, 160), (176, 208), (176, 220), (240, 320), (320, 240), (360, 640), (480, 800)];

/// What the user asked for through the menu (handled by the main loop).
enum Action {
    Open(PathBuf),
    Restart,
    SaveState,
    LoadState(PathBuf),
    Screen(u32, u32),
    TogglePause,
    Speed(f64),
    Exit,
}

// ---------------------------------------------------------------- keypad

struct Key {
    label: &'static str,
    code: i32,
}

const KEY_ROWS: usize = 3;
const KEY_COLS: usize = 5;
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

/// Key height for a client width: big enough to hit easily, growing with the window.
fn key_height(client_w: i32) -> i32 {
    (client_w / 8).clamp(44, 72)
}

// ---------------------------------------------------------------- window state

struct State {
    hwnd: HWND,
    /// Game screen size in game pixels (0 when no game is loaded).
    sw: i32,
    sh: i32,
    /// Client area size.
    cw: i32,
    ch: i32,
    keypad: bool,
    key_h: i32,
    pixels: Vec<u32>,
    inputs: Vec<Input>,
    actions: Vec<Action>,
    /// Text pasted with Ctrl+V / Shift+Insert, typed into the game as characters.
    pasted: String,
    /// Accept keys typed by other programs, i.e. Vietnamese input methods such as Unikey.
    /// Off by default: a phone gets raw keys, and Telex would turn "vcxj" into accented letters.
    vietnamese: bool,
    /// Keys held down (for repeat detection in the keyboard hook).
    held_vks: Vec<u32>,
    title: String,
    /// Keypad button held with the mouse.
    held_key: Option<usize>,
    /// The left button went down on the game screen.
    dragging: bool,
    ui_font: isize,
    settings: Settings,
    game_loaded: bool,
    /// Short name of the running game (for save-state file names).
    game: String,
    /// A short message drawn over the game, and when it disappears.
    toast: Option<(String, Instant)>,
    /// Game clock (shown in the menu).
    paused: bool,
    speed: f64,
}

impl State {
    fn keypad_h(&self) -> i32 {
        if self.keypad {
            KEY_ROWS as i32 * self.key_h + 8
        } else {
            0
        }
    }

    /// Area above the keypad.
    fn game_area(&self) -> RECT {
        RECT { left: 0, top: 0, right: self.cw, bottom: (self.ch - self.keypad_h()).max(0) }
    }

    /// Where the game screen is drawn: as large as fits, aspect kept, centred.
    fn game_rect(&self) -> RECT {
        let a = self.game_area();
        let (aw, ah) = (a.right - a.left, a.bottom - a.top);
        if self.sw <= 0 || self.sh <= 0 || aw <= 0 || ah <= 0 {
            return a;
        }
        let mut f = (aw as f64 / self.sw as f64).min(ah as f64 / self.sh as f64);
        // Snap to a whole factor when close: sharper pixels.
        if f >= 1.0 && f - f.floor() < 0.08 {
            f = f.floor();
        }
        let (gw, gh) = ((self.sw as f64 * f).round() as i32, (self.sh as f64 * f).round() as i32);
        let (x, y) = ((aw - gw) / 2, (ah - gh) / 2);
        RECT { left: x, top: y, right: x + gw, bottom: y + gh }
    }

    fn key_rect(&self, i: usize) -> RECT {
        let (row, col) = ((i / KEY_COLS) as i32, (i % KEY_COLS) as i32);
        let top = self.game_area().bottom + 4 + row * self.key_h;
        let (l, r) = (self.cw * col / KEY_COLS as i32, self.cw * (col + 1) / KEY_COLS as i32);
        RECT { left: l + 3, top: top + 2, right: r - 3, bottom: top + self.key_h - 2 }
    }

    fn key_at(&self, x: i32, y: i32) -> Option<usize> {
        if !self.keypad {
            return None;
        }
        (0..KEYPAD.len()).find(|&i| {
            let r = self.key_rect(i);
            x >= r.left && x < r.right && y >= r.top && y < r.bottom
        })
    }

    fn in_game(&self, x: i32, y: i32) -> bool {
        let r = self.game_rect();
        self.game_loaded && x >= r.left && x < r.right && y >= r.top && y < r.bottom
    }

    fn to_game(&self, x: i32, y: i32) -> (i32, i32) {
        let r = self.game_rect();
        let (gw, gh) = ((r.right - r.left).max(1), (r.bottom - r.top).max(1));
        (((x - r.left) * self.sw / gw).clamp(0, self.sw - 1), ((y - r.top) * self.sh / gh).clamp(0, self.sh - 1))
    }

    unsafe fn relayout(&mut self) {
        let mut r = RECT::default();
        GetClientRect(self.hwnd, &mut r);
        self.cw = r.right - r.left;
        self.ch = r.bottom - r.top;
        let kh = key_height(self.cw);
        if kh != self.key_h || self.ui_font == 0 {
            self.key_h = kh;
            if self.ui_font != 0 {
                DeleteObject(self.ui_font);
            }
            self.ui_font = CreateFontW(-(kh * 2 / 5), 0, 0, 0, 600, 0, 0, 0, 1, 0, 0, 5, 0, wide("Segoe UI").as_ptr());
        }
        InvalidateRect(self.hwnd, null(), 0);
    }

    /// Resize the window so the game shows at `zoom` x its size.
    unsafe fn zoom(&mut self, zoom: i32) {
        if self.sw <= 0 {
            return;
        }
        let cw = self.sw * zoom;
        let kh = if self.keypad { KEY_ROWS as i32 * key_height(cw) + 8 } else { 0 };
        self.set_client_size(cw, self.sh * zoom + kh);
    }

    unsafe fn set_client_size(&mut self, cw: i32, ch: i32) {
        let mut r = RECT { left: 0, top: 0, right: cw, bottom: ch };
        AdjustWindowRect(&mut r, WS_STYLE, 1);
        // SWP_NOMOVE | SWP_NOZORDER
        SetWindowPos(self.hwnd, 0, 0, 0, r.right - r.left, r.bottom - r.top, 0x2 | 0x4);
        // WM_SIZE arrived while the state was borrowed: lay out now.
        self.relayout();
    }

    /// Show `text` over the game for two seconds.
    unsafe fn show_toast(&mut self, text: &str) {
        self.toast = Some((text.to_string(), Instant::now() + std::time::Duration::from_secs(2)));
        InvalidateRect(self.hwnd, null(), 0);
    }

    unsafe fn update_title(&self) {
        let mut t = if self.game_loaded { format!("{} - rustJar", self.title) } else { "rustJar - chưa mở game".to_string() };
        if self.vietnamese {
            t.push_str(" [gõ tiếng Việt]");
        }
        if self.game_loaded && self.paused {
            t.push_str(" [tạm dừng]");
        } else if self.game_loaded && self.speed != 1.0 {
            t.push_str(&format!(" [x{}]", self.speed));
        }
        SetWindowTextW(self.hwnd, wide(&t).as_ptr());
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

// ---------------------------------------------------------------- menu bar

unsafe fn build_menu(s: &State) -> isize {
    let bar = CreateMenu();
    let file = CreatePopupMenu();
    let item = |m: isize, flags: u32, id: usize, text: &str| {
        AppendMenuW(m, flags, id, wide(text).as_ptr());
    };
    let loaded = if s.game_loaded { 0 } else { MF_GRAYED };
    item(file, MF_STRING, ID_OPEN, "&Mở file JAR...");
    let recent = CreatePopupMenu();
    if s.settings.recent.is_empty() {
        item(recent, MF_GRAYED, 0, "(trống)");
    }
    for (i, r) in s.settings.recent.iter().enumerate() {
        item(recent, MF_STRING, ID_RECENT + i, &format!("&{} {}", i + 1, r.replace('&', "&&")));
    }
    item(file, MF_POPUP, recent as usize, "Mở &gần đây");
    item(file, MF_STRING | loaded, ID_RESTART, "&Khởi động lại game");
    item(file, MF_SEPARATOR, 0, "");
    item(file, MF_STRING | loaded, ID_SAVE_STATE, "&Lưu trạng thái");
    let states = CreatePopupMenu();
    let saved = if s.game_loaded { list_states(&s.game) } else { Vec::new() };
    if s.game_loaded {
        item(states, MF_GRAYED, 0, &format!("Bản lưu của: {}", s.title.replace('&', "&&")));
        item(states, MF_SEPARATOR, 0, "");
    }
    if saved.is_empty() {
        item(states, MF_GRAYED, 0, "(chưa có bản lưu)");
    }
    for (i, path) in saved.iter().enumerate() {
        let label = state_label(path);
        let label = if i == 0 { format!("{label}   (mới nhất)") } else { label };
        item(states, MF_STRING, ID_STATE_SLOT + i, &label);
    }
    item(states, MF_SEPARATOR, 0, "");
    item(states, MF_STRING | loaded, ID_STATE_FOLDER, "Mở &thư mục lưu");
    item(file, MF_POPUP | loaded, states as usize, "&Tải trạng thái");
    item(file, MF_SEPARATOR, 0, "");
    item(file, MF_STRING, ID_EXIT, "T&hoát");
    item(bar, MF_POPUP, file as usize, "&Tệp");

    let opts = CreatePopupMenu();
    let check = |on: bool| if on { MF_CHECKED } else { 0 };
    item(opts, MF_STRING | check(s.keypad), ID_KEYPAD, "Hiện &bàn phím ảo");
    item(opts, MF_STRING | check(s.vietnamese), ID_VIETNAMESE, "&Gõ tiếng Việt (Unikey)");
    item(opts, MF_SEPARATOR, 0, "");
    item(opts, MF_STRING | loaded | check(s.paused), ID_PAUSE, "&Tạm dừng game");
    let speeds = CreatePopupMenu();
    for (i, &x) in SPEEDS.iter().enumerate() {
        let label = if x == 1.0 { "x1 (bình thường)".to_string() } else { format!("x{x}") };
        item(speeds, MF_STRING | check(s.speed == x), ID_SPEED + i, &label);
    }
    item(opts, MF_POPUP, speeds as usize, "Tốc độ &game");
    item(opts, MF_SEPARATOR, 0, "");
    let screens = CreatePopupMenu();
    for (i, &(w, h)) in SCREENS.iter().enumerate() {
        let label = if (w, h) == (240, 320) { format!("{w} x {h} (mặc định)") } else { format!("{w} x {h}") };
        item(screens, MF_STRING | check(s.settings.screen == (w, h)), ID_SCREEN + i, &label);
    }
    item(opts, MF_POPUP, screens as usize, "&Kích thước màn hình");
    let zoom = CreatePopupMenu();
    for z in 1..=4 {
        item(zoom, MF_STRING | loaded, ID_ZOOM + z, &format!("x&{z}"));
    }
    item(opts, MF_POPUP, zoom as usize, "&Phóng to cửa sổ");
    item(bar, MF_POPUP, opts as usize, "Tù&y chọn");
    bar
}

/// Rebuild the menu bar (checks, recent files, enabled items).
unsafe fn refresh_menu(s: &State) {
    let old = GetMenu(s.hwnd);
    SetMenu(s.hwnd, build_menu(s));
    if old != 0 {
        DestroyMenu(old);
    }
    DrawMenuBar(s.hwnd);
}

/// A file dialog; None if cancelled.
unsafe fn file_dialog(owner: HWND, save: bool, filter: &str, title: &str, dir: &str, def_ext: &str, name: &str) -> Option<PathBuf> {
    let mut buf = vec![0u16; 1024];
    for (i, u) in name.encode_utf16().take(1000).enumerate() {
        buf[i] = u;
    }
    // Filter strings are pairs separated by NULs, ending with two NULs.
    let filter: Vec<u16> = filter.encode_utf16().map(|u| if u == b'|' as u16 { 0 } else { u }).chain([0, 0]).collect();
    let (title, dir, ext) = (wide(title), wide(dir), wide(def_ext));
    let mut ofn: OPENFILENAMEW = std::mem::zeroed();
    ofn.lStructSize = std::mem::size_of::<OPENFILENAMEW>() as u32;
    ofn.hwndOwner = owner;
    ofn.lpstrFilter = filter.as_ptr();
    ofn.nFilterIndex = 1;
    ofn.lpstrFile = buf.as_mut_ptr();
    ofn.nMaxFile = buf.len() as u32;
    ofn.lpstrTitle = title.as_ptr();
    if !dir.is_empty() {
        ofn.lpstrInitialDir = dir.as_ptr();
    }
    ofn.lpstrDefExt = ext.as_ptr();
    // OFN_EXPLORER | OFN_NOCHANGEDIR | OFN_PATHMUSTEXIST, plus FILEMUSTEXIST or OVERWRITEPROMPT
    ofn.Flags = 0x80000 | 0x8 | 0x800 | if save { 0x2 } else { 0x1000 };
    let ok = if save { GetSaveFileNameW(&mut ofn) } else { GetOpenFileNameW(&mut ofn) };
    if ok == 0 {
        return None;
    }
    let n = buf.iter().position(|&u| u == 0).unwrap_or(buf.len());
    Some(PathBuf::from(String::from_utf16_lossy(&buf[..n])))
}

unsafe fn message(owner: HWND, text: &str, error: bool) {
    MessageBoxW(owner, wide(text).as_ptr(), wide("rustJar").as_ptr(), if error { 0x10 } else { 0x40 });
}


unsafe fn on_command(h: HWND, id: usize) {
    // Dialogs run their own message loop: take what is needed from the state first.
    let (game, last_dir) = with_state(|s| (s.game.clone(), s.settings.last_dir.clone())).unwrap_or_default();
    let action = match id {
        ID_OPEN => file_dialog(h, false, "Game J2ME (*.jar)|*.jar|Tất cả|*.*", "Mở file JAR", &last_dir, "jar", "").map(Action::Open),
        ID_RESTART => Some(Action::Restart),
        ID_SAVE_STATE => Some(Action::SaveState),
        ID_STATE_FOLDER => {
            let dir = states_dir(&game);
            let _ = std::fs::create_dir_all(&dir);
            ShellExecuteW(h, wide("open").as_ptr(), wide(&dir.display().to_string()).as_ptr(), null(), null(), 1);
            None
        }
        _ if (ID_STATE_SLOT..ID_STATE_SLOT + MAX_STATES).contains(&id) => {
            list_states(&game).get(id - ID_STATE_SLOT).cloned().map(Action::LoadState)
        }
        ID_EXIT => Some(Action::Exit),
        ID_KEYPAD => {
            with_state(|s| {
                s.keypad = !s.keypad;
                s.settings.keypad = s.keypad;
                s.settings.save();
                // Keep the game the same size: grow or shrink the window by the keypad.
                let kh = KEY_ROWS as i32 * s.key_h + 8;
                let (cw, ch) = (s.cw, if s.keypad { s.ch + kh } else { (s.ch - kh).max(80) });
                s.set_client_size(cw, ch);
                s.relayout();
                refresh_menu(s);
            });
            None
        }
        ID_VIETNAMESE => {
            toggle_vietnamese();
            None
        }
        ID_PAUSE => Some(Action::TogglePause),
        _ if (ID_SPEED..ID_SPEED + SPEEDS.len()).contains(&id) => Some(Action::Speed(SPEEDS[id - ID_SPEED])),
        _ if (ID_SCREEN..ID_SCREEN + SCREENS.len()).contains(&id) => {
            let (w, h) = SCREENS[id - ID_SCREEN];
            Some(Action::Screen(w, h))
        }
        _ if (ID_ZOOM + 1..=ID_ZOOM + 4).contains(&id) => {
            with_state(|s| s.zoom((id - ID_ZOOM) as i32));
            None
        }
        _ if (ID_RECENT..ID_RECENT + 8).contains(&id) => {
            with_state(|s| s.settings.recent.get(id - ID_RECENT).cloned()).flatten().map(|p| Action::Open(PathBuf::from(p)))
        }
        _ => None,
    };
    if let Some(a) = action {
        with_state(|s| s.actions.push(a));
    }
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
        WM_SIZE => {
            with_state(|s| s.relayout());
            0
        }
        WM_GETMINMAXINFO => {
            let mm = &mut *(l as *mut MINMAXINFO);
            mm.min_track = POINT { x: 220, y: 200 };
            0
        }
        WM_COMMAND => {
            on_command(h, w & 0xFFFF);
            0
        }
        WM_DROPFILES => {
            let mut buf = [0u16; 1024];
            let n = DragQueryFileW(w as isize, 0, buf.as_mut_ptr(), buf.len() as u32) as usize;
            DragFinish(w as isize);
            if n > 0 {
                let p = PathBuf::from(String::from_utf16_lossy(&buf[..n]));
                with_state(|s| s.actions.push(Action::Open(p)));
            }
            0
        }
        WM_LBUTTONDOWN => {
            let (x, y) = lparam_xy(l);
            with_state(|s| {
                if s.in_game(x, y) {
                    let (gx, gy) = s.to_game(x, y);
                    s.inputs.push(Input::PointerPressed(gx, gy));
                    s.dragging = true;
                } else if let Some(k) = s.key_at(x, y) {
                    if s.game_loaded {
                        s.inputs.push(Input::KeyPressed(KEYPAD[k].code));
                    }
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
                    if s.game_loaded {
                        s.inputs.push(Input::KeyReleased(KEYPAD[k].code));
                    }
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
            // Losing focus releases a held keypad button so the game does not see a stuck press.
            if w & 0xFFFF == 0 {
                with_state(|s| {
                    if let Some(k) = s.held_key.take() {
                        s.inputs.push(Input::KeyReleased(KEYPAD[k].code));
                    }
                    s.held_vks.clear();
                });
            }
            DefWindowProcW(h, msg, w, l)
        }
        WM_CLOSE => {
            with_state(|s| s.actions.push(Action::Exit));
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
// events (not LLKHF_INJECTED ones) and ignores the window messages. "Gõ tiếng Việt" in the
// options menu switches to the normal (input-method processed) messages instead.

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
        s.update_title();
        refresh_menu(s);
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
            if s.vietnamese || !s.game_loaded || GetForegroundWindow() != s.hwnd {
                return;
            }
            let vk = k.vk;
            if msg == WM_KEYDOWN || msg == WM_SYSKEYDOWN {
                let repeat = s.held_vks.contains(&vk);
                if !repeat {
                    s.held_vks.push(vk);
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
    let area = s.game_area();
    let black = CreateSolidBrush(rgb(0x10, 0x10, 0x12));
    let g = s.game_rect();
    if s.game_loaded && !s.pixels.is_empty() {
        // Letterbox bars around the game.
        for r in [
            RECT { left: area.left, top: area.top, right: area.right, bottom: g.top },
            RECT { left: area.left, top: g.bottom, right: area.right, bottom: area.bottom },
            RECT { left: area.left, top: g.top, right: g.left, bottom: g.bottom },
            RECT { left: g.right, top: g.top, right: area.right, bottom: g.bottom },
        ] {
            if r.right > r.left && r.bottom > r.top {
                FillRect(dc, &r, black);
            }
        }
        let bi = BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: s.sw,
            biHeight: -s.sh, // top-down
            biPlanes: 1,
            biBitCount: 32,
            ..Default::default()
        };
        let (gw, gh) = (g.right - g.left, g.bottom - g.top);
        if gw % s.sw == 0 && gh % s.sh == 0 {
            SetStretchBltMode(dc, 3); // COLORONCOLOR: crisp pixels at whole factors
        } else {
            SetStretchBltMode(dc, 4); // HALFTONE: smooth at other sizes
            SetBrushOrgEx(dc, 0, 0, null_mut());
        }
        StretchDIBits(dc, g.left, g.top, gw, gh, 0, 0, s.sw, s.sh, s.pixels.as_ptr() as *const c_void, &bi, 0, 0x00CC_0020);
    } else {
        FillRect(dc, &area, black);
        if !s.game_loaded {
            SetBkMode(dc, 1);
            SetTextColor(dc, rgb(0xB0, 0xB4, 0xBC));
            let old = SelectObject(dc, s.ui_font);
            let text: Vec<u16> = "Chưa mở game\n\nTệp ▸ Mở file JAR...\nhoặc kéo thả file .jar vào đây".encode_utf16().collect();
            let mut r = area;
            let mut measure = r;
            // DT_CALCRECT | DT_CENTER | DT_WORDBREAK, then centre vertically.
            DrawTextW(dc, text.as_ptr(), text.len() as i32, &mut measure, 0x400 | 0x1 | 0x10);
            let th = measure.bottom - measure.top;
            r.top = (area.bottom - th) / 2;
            DrawTextW(dc, text.as_ptr(), text.len() as i32, &mut r, 0x1 | 0x10);
            SelectObject(dc, old);
        }
    }
    DeleteObject(black);
    if let Some((text, _)) = &s.toast {
        let t: Vec<u16> = text.encode_utf16().collect();
        let old = SelectObject(dc, s.ui_font);
        let mut m = RECT::default();
        DrawTextW(dc, t.as_ptr(), t.len() as i32, &mut m, 0x400 | 0x20); // DT_CALCRECT | DT_SINGLELINE
        let (tw, th) = (m.right - m.left, m.bottom - m.top);
        let x = (area.right - tw) / 2;
        let mut box_r = RECT { left: x - 14, top: area.top + 12, right: x + tw + 14, bottom: area.top + 12 + th + 12 };
        let bg = CreateSolidBrush(rgb(0x20, 0x60, 0x30));
        FillRect(dc, &box_r, bg);
        DeleteObject(bg);
        SetBkMode(dc, 1);
        SetTextColor(dc, rgb(0xFF, 0xFF, 0xFF));
        DrawTextW(dc, t.as_ptr(), t.len() as i32, &mut box_r, 0x1 | 0x4 | 0x20);
        SelectObject(dc, old);
    }
    if !s.keypad {
        return;
    }
    let bg = CreateSolidBrush(rgb(0x20, 0x22, 0x26));
    let key_bg = CreateSolidBrush(rgb(0x3A, 0x3D, 0x44));
    let key_down = CreateSolidBrush(rgb(0x5A, 0x7F, 0xC0));
    FillRect(dc, &RECT { left: 0, top: area.bottom, right: s.cw, bottom: s.ch }, bg);
    SetBkMode(dc, 1);
    SetTextColor(dc, if s.game_loaded { rgb(0xE8, 0xE8, 0xE8) } else { rgb(0x80, 0x84, 0x8C) });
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

struct WinHost {
    log: Option<LogSink>,
    frames: u64,
}

impl Host for WinHost {
    fn console(&mut self, stream: ConsoleStream, text: &str) {
        j2me_host::print_console(stream, text);
        if let Some(l) = &self.log {
            l.write(text);
        }
    }
    fn frame(&mut self, argb: &[u32], width: u32, height: u32) {
        self.frames += 1;
        with_state(|s| {
            if width as i32 == s.sw && height as i32 == s.sh {
                s.pixels.clear();
                s.pixels.extend_from_slice(argb);
                let r = s.game_rect();
                unsafe { InvalidateRect(s.hwnd, &r, 0) };
            }
        });
    }
}

// ---------------------------------------------------------------- sessions

/// A running game.
pub struct Session {
    pub vm: Vm,
    /// Event signalled when sockets or sounds have news.
    pub waker: isize,
    /// Window title (the MIDlet's name).
    pub title: String,
    /// Short name (jar file stem) for save-state files.
    pub game: String,
    pub path: PathBuf,
    pub screen: (u32, u32),
}

/// Creates a session for a jar and a screen size.
pub type Factory<'a> = &'a mut dyn FnMut(&Path, (u32, u32)) -> Result<Session, String>;

/// Saves and restores a session's state (see crate::state).
pub struct StateIo<'a> {
    pub save: &'a dyn Fn(&mut Session, &Path) -> Result<(), String>,
    pub load: &'a dyn Fn(&mut Session, &Path) -> Result<(), String>,
}

/// What to do once the running game has stopped.
enum Then {
    Open(PathBuf),
    Exit,
}

/// Run the window until the user quits. `initial`: a jar to open right away. `screen`: a screen
/// size forced from the command line (otherwise the one in the settings).
pub fn run_app(initial: Option<PathBuf>, screen: Option<(u32, u32)>, scale: Option<u32>, factory: Factory, io: StateIo) -> Result<(), String> {
    unsafe {
        SetProcessDPIAware();
        let mut settings = Settings::load();
        if let Some(sz) = screen {
            settings.screen = sz;
        }
        let inst = GetModuleHandleW(null());
        let class = wide("rustjar");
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
        let (sw, sh) = (settings.screen.0 as i32, settings.screen.1 as i32);
        // Default size: the largest whole zoom (up to 4) whose window fits in the work area.
        let outer = |z: i32| {
            let kh = if settings.keypad { KEY_ROWS as i32 * key_height(sw * z) + 8 } else { 0 };
            let mut r = RECT { left: 0, top: 0, right: sw * z, bottom: sh * z + kh };
            AdjustWindowRect(&mut r, WS_STYLE, 1);
            r
        };
        let zoom = match scale {
            Some(z) => z.max(1) as i32,
            None => {
                // SM_CXMAXIMIZED / SM_CYMAXIMIZED: a maximized window, i.e. the work area.
                let (mw, mh) = (GetSystemMetrics(61), GetSystemMetrics(62));
                (1..=4).rev().find(|&z| {
                    let r = outer(z);
                    r.right - r.left <= mw && r.bottom - r.top <= mh - 16
                })
                .unwrap_or(1)
            }
        };
        let r = outer(zoom);
        let (mut x, mut y, mut w, mut h) = (0x8000_0000u32 as i32, 0x8000_0000u32 as i32, r.right - r.left, r.bottom - r.top);
        if let (Some((sx, sy, ww, wh)), None) = (settings.window, scale) {
            // Keep a saved position only if it is (mostly) on the screen.
            let (vw, vh) = (GetSystemMetrics(78), GetSystemMetrics(79)); // SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN
            if sx > -ww / 2 && sy >= -10 && sx < vw - 50 && sy < vh - 50 {
                (x, y, w, h) = (sx, sy, ww, wh);
            }
        }
        let keypad = settings.keypad;
        let mut state = State {
            hwnd: 0,
            sw: 0,
            sh: 0,
            cw: 0,
            ch: 0,
            keypad,
            key_h: 0,
            pixels: Vec::new(),
            inputs: Vec::new(),
            actions: Vec::new(),
            pasted: String::new(),
            held_key: None,
            dragging: false,
            vietnamese: false,
            held_vks: Vec::new(),
            title: String::new(),
            ui_font: 0,
            settings,
            game_loaded: false,
            game: String::new(),
            toast: None,
            paused: false,
            speed: 1.0,
        };
        let hwnd = CreateWindowExW(0, class.as_ptr(), wide("rustJar").as_ptr(), WS_STYLE, x, y, w, h, 0, 0, inst, null_mut());
        if hwnd == 0 {
            return Err("CreateWindowExW failed".into());
        }
        state.hwnd = hwnd;
        SetMenu(hwnd, build_menu(&state));
        STATE.with(|s| *s.borrow_mut() = Some(state));
        with_state(|s| {
            s.relayout();
            s.update_title();
        });
        DragAcceptFiles(hwnd, 1);
        SetWindowPos(hwnd, 0, 0, 0, 0, 0, 0x1 | 0x2 | 0x4 | 0x40); // SWP_SHOWWINDOW
        let _ = WS_VISIBLE;

        // CREATE_WAITABLE_TIMER_HIGH_RESOLUTION (Windows 10 1803+): precise sleeps without
        // raising the system timer rate.
        let mut timer = CreateWaitableTimerExW(null(), null(), 0x2, 0x1F_0003);
        if timer == 0 {
            timer = CreateWaitableTimerExW(null(), null(), 0, 0x1F_0003);
        }
        let hook = SetWindowsHookExW(13 /* WH_KEYBOARD_LL */, keyboard_hook, inst, 0);

        let mut session: Option<Session> = None;
        let mut clock = Clock::new();
        // Remote control (rustjar-ctl): its own event wakes the loop when a command arrives.
        let ctl_waker = j2me_host::Waker::new();
        let hub = Hub::start("desktop", ctl_waker).map_err(|e| eprintln!("remote control unavailable: {e}")).ok();
        let mut host = WinHost { log: hub.as_ref().map(|h| h.log_sink()), frames: 0 };
        // Inputs from remote commands, at game-clock times.
        let mut scheduled: Vec<(u64, Input)> = Vec::new();
        let (mut fps, mut fps_at, mut fps_frames) = (0.0f64, Instant::now(), 0u64);
        // Stopping the running game: deadline (ms of its clock) and what comes next.
        let mut stopping: Option<(u64, Then)> = None;
        let mut to_open = initial;
        let mut quit = false;
        let mut msg: MSG = std::mem::zeroed();
        'main: loop {
            if let Some(p) = to_open.take() {
                let screen = with_state(|s| s.settings.screen).unwrap_or((240, 320));
                match factory(&p, screen) {
                    Ok(sess) => {
                        with_state(|s| {
                            s.sw = sess.screen.0 as i32;
                            s.sh = sess.screen.1 as i32;
                            s.pixels.clear();
                            s.game_loaded = true;
                            s.title = sess.title.clone();
                            s.game = sess.game.clone();
                            s.settings.add_recent(&p.display().to_string());
                            s.settings.save();
                            s.update_title();
                            refresh_menu(s);
                            InvalidateRect(s.hwnd, null(), 0);
                        });
                        if let Some(h) = &hub {
                            h.set_game(&sess.title);
                        }
                        session = Some(sess);
                        // A new game starts at time 0, running, at the chosen speed.
                        clock = Clock::new();
                        clock.set_speed(with_state(|s| {
                            s.paused = false;
                            s.speed
                        })
                        .unwrap_or(1.0));
                        scheduled.clear();
                    }
                    Err(e) => message(hwnd, &format!("Không mở được game:\n{}\n\n{e}", p.display()), true),
                }
            }
            while PeekMessageW(&mut msg, 0, 0, 0, 1) != 0 {
                if msg.message == WM_QUIT {
                    break 'main;
                }
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            let now = clock.now();
            if let Some(h) = &hub {
                for req in h.poll() {
                    let cmd = req.cmd.clone();
                    let Some(sess) = session.as_mut() else {
                        let r = match cmd {
                            Cmd::Open(p) => {
                                with_state(|s| s.actions.push(Action::Open(PathBuf::from(p))));
                                Reply::ok("opening")
                            }
                            Cmd::Quit => {
                                with_state(|s| s.actions.push(Action::Exit));
                                Reply::ok("bye")
                            }
                            Cmd::Info => Reply::ok("game=\n"),
                            _ => Reply::err("no game is open (use: open JAR)"),
                        };
                        req.answer(r);
                        continue;
                    };
                    if let Some(list) = control::inputs(&cmd) {
                        for (dt, i) in list {
                            scheduled.push((now + dt, i));
                        }
                        scheduled.sort_by_key(|x| x.0);
                        req.answer(Reply::ok(""));
                        continue;
                    }
                    let common = with_state(|s| {
                        let frame = control::Frame { argb: &s.pixels, width: s.sw as u32, height: s.sh as u32, seq: host.frames };
                        control::execute_common(&mut sess.vm, Some(frame), &cmd, &req.data)
                    })
                    .flatten();
                    if let Some(r) = common {
                        req.answer(r);
                        continue;
                    }
                    let r = match cmd {
                        Cmd::Info => Reply::ok(control::info_lines(&sess.vm, &sess.title, &clock, fps)),
                        Cmd::SaveState(path) => {
                            let p = path.map(PathBuf::from).map_or_else(|| new_state_path(&sess.game), Ok);
                            match p.and_then(|p| (io.save)(sess, &p).map(|_| p)) {
                                Ok(p) => {
                                    with_state(|s| {
                                        s.show_toast(&format!("Đã lưu trạng thái  {}", state_label(&p)));
                                        refresh_menu(s);
                                    });
                                    Reply::ok(format!("saved {}", p.display()))
                                }
                                Err(e) => Reply::err(e),
                            }
                        }
                        Cmd::LoadState(path) => match path.map(PathBuf::from).or_else(|| list_states(&sess.game).into_iter().next()) {
                            None => Reply::err("no save state"),
                            Some(p) => match (io.load)(sess, &p) {
                                Ok(()) => {
                                    clock.set_now(sess.vm.now_ms());
                                    scheduled.clear();
                                    with_state(|s| {
                                        s.held_vks.clear();
                                        s.show_toast(&format!("Đã tải trạng thái  {}", state_label(&p)));
                                    });
                                    Reply::ok(format!("loaded {}", p.display()))
                                }
                                Err(e) => Reply::err(e),
                            },
                        },
                        Cmd::Pause | Cmd::Resume => {
                            let pause = matches!(cmd, Cmd::Pause);
                            if pause { clock.pause() } else { clock.resume() }
                            with_state(|s| {
                                s.paused = pause;
                                s.update_title();
                                refresh_menu(s);
                            });
                            Reply::ok(if pause { "paused" } else { "running" })
                        }
                        Cmd::Speed(x) => {
                            clock.set_speed(x);
                            with_state(|s| {
                                s.speed = x;
                                s.update_title();
                                refresh_menu(s);
                            });
                            Reply::ok(format!("speed {x}"))
                        }
                        Cmd::Open(p) => {
                            with_state(|s| s.actions.push(Action::Open(PathBuf::from(p))));
                            Reply::ok("opening")
                        }
                        Cmd::Restart => {
                            with_state(|s| s.actions.push(Action::Restart));
                            Reply::ok("restarting")
                        }
                        Cmd::Quit => {
                            with_state(|s| s.actions.push(Action::Exit));
                            Reply::ok("bye")
                        }
                        _ => Reply::err("unsupported"),
                    };
                    req.answer(r);
                }
            }
            let toast_left = with_state(|s| match &s.toast {
                Some((_, until)) if Instant::now() >= *until => {
                    s.toast = None;
                    InvalidateRect(s.hwnd, null(), 0);
                    None
                }
                Some((_, until)) => Some(until.saturating_duration_since(Instant::now()).as_millis() as u64 + 1),
                None => None,
            })
            .flatten();
            let (inputs, pasted, actions) = with_state(|s| {
                (std::mem::take(&mut s.inputs), std::mem::take(&mut s.pasted), std::mem::take(&mut s.actions))
            })
            .unwrap_or_default();
            for a in actions {
                let then = match a {
                    Action::Open(p) => Then::Open(p),
                    Action::Restart => match &session {
                        Some(sess) => Then::Open(sess.path.clone()),
                        None => continue,
                    },
                    Action::Screen(w, h) => {
                        with_state(|s| {
                            s.settings.screen = (w, h);
                            s.settings.save();
                            refresh_menu(s);
                        });
                        match &session {
                            Some(sess) => Then::Open(sess.path.clone()),
                            None => continue,
                        }
                    }
                    Action::Exit => Then::Exit,
                    Action::TogglePause => {
                        if session.is_some() {
                            with_state(|s| {
                                s.paused = !s.paused;
                                if s.paused { clock.pause() } else { clock.resume() }
                                s.update_title();
                                refresh_menu(s);
                            });
                        }
                        continue;
                    }
                    Action::Speed(x) => {
                        clock.set_speed(x);
                        with_state(|s| {
                            s.speed = x;
                            s.update_title();
                            refresh_menu(s);
                        });
                        continue;
                    }
                    Action::SaveState => {
                        if let Some(sess) = session.as_mut() {
                            match new_state_path(&sess.game).and_then(|p| (io.save)(sess, &p).map(|_| p)) {
                                Ok(p) => with_state(|s| {
                                    s.show_toast(&format!("Đã lưu trạng thái  {}", state_label(&p)));
                                    refresh_menu(s);
                                })
                                .unwrap_or(()),
                                Err(e) => message(hwnd, &format!("Không lưu được trạng thái:\n{e}"), true),
                            }
                        }
                        continue;
                    }
                    Action::LoadState(p) => {
                        if let Some(sess) = session.as_mut() {
                            match (io.load)(sess, &p) {
                                Ok(()) => {
                                    // The game's clock goes on from the saved time.
                                    clock.set_now(sess.vm.now_ms());
                                    scheduled.clear();
                                    with_state(|s| {
                                        s.held_vks.clear();
                                        s.show_toast(&format!("Đã tải trạng thái  {}", state_label(&p)));
                                    });
                                }
                                Err(e) => message(hwnd, &format!("Không tải được trạng thái:\n{e}"), true),
                            }
                        }
                        continue;
                    }
                };
                match (&session, &stopping) {
                    (None, _) => match then {
                        Then::Open(p) => to_open = Some(p),
                        Then::Exit => quit = true,
                    },
                    // Let the MIDlet save its data in destroyApp, but do not wait forever.
                    (Some(_), None) => {
                        if let Some(sess) = session.as_mut() {
                            sess.vm.input(Input::Destroy);
                        }
                        // The game must run to stop: no pause, normal speed.
                        clock.resume();
                        clock.set_speed(1.0);
                        with_state(|s| s.paused = false);
                        stopping = Some((clock.now() + 1500, then));
                    }
                    // Already stopping: the latest request wins (Exit always does).
                    (Some(_), Some(_)) => {
                        if let Some(st) = stopping.as_mut() {
                            if !matches!(st.1, Then::Exit) {
                                st.1 = then;
                            }
                        }
                    }
                }
            }
            if quit {
                break;
            }
            let Some(sess) = session.as_mut() else {
                if to_open.is_none() {
                    let h = [ctl_waker.0];
                    MsgWaitForMultipleObjects(1, h.as_ptr(), 0, INFINITE, QS_ALLINPUT);
                }
                continue;
            };
            for i in inputs {
                sess.vm.input(i);
            }
            while scheduled.first().is_some_and(|x| x.0 <= now) {
                sess.vm.input(scheduled.remove(0).1);
            }
            if clock.paused() && stopping.is_none() {
                // Nothing runs: wait for the user, a remote command or the toast to go.
                let h = [ctl_waker.0, timer];
                let mut n = 1;
                if let (Some(ms), true) = (toast_left, timer != 0) {
                    let due: i64 = -(ms as i64 * 10_000);
                    SetWaitableTimer(timer, &due, 0, null(), null(), 0);
                    n = 2;
                }
                MsgWaitForMultipleObjects(n, h.as_ptr(), 0, INFINITE, QS_ALLINPUT);
                continue;
            }
            if !pasted.is_empty() {
                sess.vm.input_text(&pasted);
            }
            let wake = sess.vm.run_until(now, &mut host).map_err(|e| format!("vm error: {e}"));
            if fps_at.elapsed().as_millis() >= 1000 {
                fps = (host.frames - fps_frames) as f64 / fps_at.elapsed().as_secs_f64();
                fps_frames = host.frames;
                fps_at = Instant::now();
            }
            let wake = match wake {
                Ok(w) => w,
                Err(e) => {
                    message(hwnd, &format!("Game bị lỗi và phải dừng:\n{e}"), true);
                    Wake::Exited
                }
            };
            let finished = matches!(wake, Wake::Exited) || stopping.as_ref().is_some_and(|s| now >= s.0);
            if finished {
                session = None;
                scheduled.clear();
                if let Some(h) = &hub {
                    h.set_game("");
                }
                with_state(|s| {
                    s.game_loaded = false;
                    s.pixels.clear();
                    s.held_vks.clear();
                    s.update_title();
                    refresh_menu(s);
                    InvalidateRect(s.hwnd, null(), 0);
                });
                match stopping.take() {
                    Some((_, Then::Open(p))) => to_open = Some(p),
                    // The user closed the window, or the MIDlet exited by itself.
                    Some((_, Then::Exit)) | None => break,
                }
                continue;
            }
            let wait_ms = match wake {
                Wake::Exited => 0,
                Wake::At(t) if t <= now => continue,
                Wake::At(t) => t - now,
                Wake::OnInput => u64::MAX,
            };
            let wait_ms = match &stopping {
                Some((d, _)) => wait_ms.min(d.saturating_sub(now)),
                None => wait_ms,
            };
            let wait_ms = wait_ms.min(scheduled.first().map_or(u64::MAX, |x| x.0.saturating_sub(now)));
            // Game-clock time to real time; the toast is in real time.
            let wait_ms = clock.real_ms(wait_ms).min(toast_left.unwrap_or(u64::MAX));
            // Wake on window messages, socket or sound news, remote commands or the VM's next
            // deadline.
            let mut handles = [ctl_waker.0, sess.waker, 0];
            let mut n = if sess.waker != 0 { 2 } else { 1 };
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
        // Remember the window's place for next time (not when minimized).
        with_state(|s| {
            if IsIconic(s.hwnd) == 0 {
                let mut r = RECT::default();
                GetWindowRect(s.hwnd, &mut r);
                s.settings.window = Some((r.left, r.top, r.right - r.left, r.bottom - r.top));
                s.settings.save();
            }
            if s.ui_font != 0 {
                DeleteObject(s.ui_font);
            }
        });
        DestroyWindow(hwnd);
        STATE.with(|s| *s.borrow_mut() = None);
    }
    Ok(())
}
