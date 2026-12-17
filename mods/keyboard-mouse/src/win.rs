//! The Windows side: raw mouse input on a thread of its own, the keyboard,
//! and the cursor (hidden over the title's window, kept inside it).
//!
//! Raw input comes from a message-only window with `RIDEV_INPUTSINK`, so
//! counts arrive as the mouse reports them (1000 Hz and more) and not behind
//! the title's once-a-frame message pump. Windows keeps one raw mouse target
//! for the process; nothing else in it registers one (a check once a second
//! puts ours back if that ever changes, a few times at most).
//!
//! The cursor is hidden by subclassing the title's window (`GWLP_WNDPROC`,
//! changed from our thread, which Windows allows inside one process) and
//! answering `WM_SETCURSOR` over the client area with no cursor while the
//! mouse is captured; every other message goes to the window's own procedure.

use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};

use windows_sys::Win32::Foundation::{ERROR_CLASS_ALREADY_EXISTS, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::ClientToScreen;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Threading::{
    GetCurrentProcessId, GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_ABOVE_NORMAL,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;
use windows_sys::Win32::UI::Input::{
    GetRawInputData, GetRegisteredRawInputDevices, HRAWINPUT, MOUSE_MOVE_ABSOLUTE, RAWINPUT, RAWINPUTDEVICE,
    RAWINPUTHEADER, RID_INPUT, RIDEV_INPUTSINK, RIM_TYPEMOUSE, RegisterRawInputDevices,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CallWindowProcW, ClipCursor, CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GWLP_WNDPROC,
    GetClientRect, GetClipCursor, GetForegroundWindow, GetMessageW, GetWindowLongPtrW, GetWindowThreadProcessId,
    HTCLIENT, HWND_MESSAGE, KillTimer, MSG, PostMessageW, RegisterClassExW, SetCursor, SetCursorPos, SetTimer,
    SetWindowLongPtrW, WM_INPUT, WM_NCDESTROY, WM_SETCURSOR, WM_TIMER, WNDCLASSEXW, WNDPROC,
};

use larp_mod_api::Level;

use crate::look::{self, CAPTURED, RAW_DELTA, ROUTE_STICK, STICK_DELTA, now_us};
use crate::mouse::ButtonLatch;

// ---- The mouse, from raw input ----

/// The mouse's button downs (for clicks shorter than a poll).
pub static LATCH: ButtonLatch = ButtonLatch::new();
/// Wheel counts since the pad's last poll (120 to a notch).
static WHEEL: AtomicU32 = AtomicU32::new(0);

const RI_MOUSE_LEFT_BUTTON_DOWN: u16 = 0x0001;
const RI_MOUSE_RIGHT_BUTTON_DOWN: u16 = 0x0004;
const RI_MOUSE_MIDDLE_BUTTON_DOWN: u16 = 0x0010;
const RI_MOUSE_BUTTON_4_DOWN: u16 = 0x0040;
const RI_MOUSE_BUTTON_5_DOWN: u16 = 0x0100;
const RI_MOUSE_WHEEL: u16 = 0x0400;

/// The wheel counts gathered since the last call (positive: up).
pub fn take_wheel() -> i32 {
    WHEEL.swap(0, Ordering::AcqRel) as i32
}

pub fn clear_wheel() {
    WHEEL.store(0, Ordering::Relaxed);
}

/// The mouse buttons down now, a bit per virtual key (1, 2, 4, 5, 6).
pub fn physical_buttons() -> u32 {
    [1u8, 2, 4, 5, 6].into_iter().filter(|&vk| key_down(vk)).fold(0, |v, vk| v | 1 << vk)
}

/// Whether a virtual key is down now.
pub fn key_down(vk: u8) -> bool {
    // SAFETY: a plain query.
    unsafe { GetAsyncKeyState(i32::from(vk)) < 0 }
}

/// A `WM_INPUT`'s mouse: the counts, the button downs, the wheel. Only while
/// the mouse is captured; a button's release is the pad's own reading.
fn raw_input(lparam: LPARAM) {
    if !CAPTURED.load(Ordering::Relaxed) {
        return;
    }
    let mut buf = [0u64; 8];
    let mut size = size_of_val(&buf) as u32;
    // SAFETY: a buffer as large as a mouse's RAWINPUT (48 bytes on x64).
    let read = unsafe {
        GetRawInputData(
            lparam as HRAWINPUT,
            RID_INPUT,
            buf.as_mut_ptr().cast(),
            &mut size,
            size_of::<RAWINPUTHEADER>() as u32,
        )
    };
    if read == u32::MAX || (read as usize) < size_of::<RAWINPUTHEADER>() + 24 {
        return;
    }
    // SAFETY: aligned (a `u64` buffer), and a whole RAWINPUT was read.
    let raw = unsafe { &*(buf.as_ptr() as *const RAWINPUT) };
    if raw.header.dwType != RIM_TYPEMOUSE {
        return;
    }
    // SAFETY: a mouse's input.
    let mouse = unsafe { &raw.data.mouse };
    // SAFETY: the button fields are the same bytes whichever way they are read.
    let (flags, data) = unsafe { (mouse.Anonymous.Anonymous.usButtonFlags, mouse.Anonymous.Anonymous.usButtonData) };
    let now = now_us();
    for (bit, vk) in [
        (RI_MOUSE_LEFT_BUTTON_DOWN, 1u8),
        (RI_MOUSE_RIGHT_BUTTON_DOWN, 2),
        (RI_MOUSE_MIDDLE_BUTTON_DOWN, 4),
        (RI_MOUSE_BUTTON_4_DOWN, 5),
        (RI_MOUSE_BUTTON_5_DOWN, 6),
    ] {
        if flags & bit != 0 {
            LATCH.note_down(vk, now);
        }
    }
    if flags & RI_MOUSE_WHEEL != 0 {
        WHEEL.fetch_add(i32::from(data as i16) as u32, Ordering::AcqRel);
    }
    // Relative motion only (a tablet's absolute positions are left out).
    if mouse.usFlags & MOUSE_MOVE_ABSOLUTE == 0 && (mouse.lLastX != 0 || mouse.lLastY != 0) {
        if ROUTE_STICK.load(Ordering::Relaxed) {
            STICK_DELTA.add(mouse.lLastX, mouse.lLastY);
        } else {
            RAW_DELTA.add(mouse.lLastX, mouse.lLastY, now);
        }
    }
}

unsafe extern "system" fn raw_wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if msg == WM_INPUT {
        raw_input(lparam);
    }
    // SAFETY: Win32 requires DefWindowProcW on WM_INPUT so the system frees the input buffer.
    unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
}

const OWNER_TIMER: usize = 1;
const OWNER_CHECK_MS: u32 = 1000;
/// How many times the registration is put back after another component took it.
const OWNER_RETRIES: u32 = 3;

fn register(hwnd: HWND) -> bool {
    let rid = RAWINPUTDEVICE { usUsagePage: 0x01, usUsage: 0x02, dwFlags: RIDEV_INPUTSINK, hwndTarget: hwnd };
    // SAFETY: one device entry for a window of this thread.
    unsafe { RegisterRawInputDevices(&rid, 1, size_of::<RAWINPUTDEVICE>() as u32) != 0 }
}

/// Whether the process's mouse raw input still goes to `ours`.
fn still_ours(ours: HWND) -> bool {
    let mut list = [RAWINPUTDEVICE { usUsagePage: 0, usUsage: 0, dwFlags: 0, hwndTarget: std::ptr::null_mut() }; 16];
    let mut count = list.len() as u32;
    // SAFETY: room for `count` entries of the size given.
    let got =
        unsafe { GetRegisteredRawInputDevices(list.as_mut_ptr(), &mut count, size_of::<RAWINPUTDEVICE>() as u32) };
    if got == u32::MAX {
        return true;
    }
    let mouse = list.iter().take(got as usize).find(|d| d.usUsagePage == 0x01 && d.usUsage == 0x02);
    mouse.is_some_and(|d| d.hwndTarget == ours)
}

/// Starts the raw-input thread; `Err` says why it could not (the keys still
/// work; the mouse does not).
pub fn start_raw_input() -> Result<(), String> {
    let (tx, rx) = std::sync::mpsc::sync_channel::<Result<(), String>>(1);
    std::thread::Builder::new()
        .name("keyboard-mouse raw input".into())
        .spawn(move || raw_thread(tx))
        .map_err(|e| format!("could not start the raw-input thread: {e}"))?;
    rx.recv_timeout(std::time::Duration::from_millis(1000))
        .map_err(|_| "the raw-input thread did not start in time".to_owned())?
}

fn raw_thread(tx: std::sync::mpsc::SyncSender<Result<(), String>>) {
    // SAFETY: raising this light I/O thread keeps the mouse steady under CPU load.
    unsafe { SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_ABOVE_NORMAL) };
    let class: Vec<u16> = "KeyboardMouseRawInput\0".encode_utf16().collect();
    // SAFETY: null asks for the executable's own module.
    let hinstance = unsafe { GetModuleHandleW(std::ptr::null()) };
    let wc = WNDCLASSEXW {
        cbSize: size_of::<WNDCLASSEXW>() as u32,
        style: 0,
        lpfnWndProc: Some(raw_wndproc),
        cbClsExtra: 0,
        cbWndExtra: 0,
        hInstance: hinstance,
        hIcon: std::ptr::null_mut(),
        hCursor: std::ptr::null_mut(),
        hbrBackground: std::ptr::null_mut(),
        lpszMenuName: std::ptr::null(),
        lpszClassName: class.as_ptr(),
        hIconSm: std::ptr::null_mut(),
    };
    // SAFETY: a valid class with a static procedure and a NUL-terminated name.
    if unsafe { RegisterClassExW(&wc) } == 0 {
        let err = std::io::Error::last_os_error();
        if err.raw_os_error() != Some(ERROR_CLASS_ALREADY_EXISTS as i32) {
            let _ = tx.send(Err(format!("RegisterClassExW failed: {err}")));
            return;
        }
    }
    // SAFETY: a hidden message-only window, owned by this thread.
    let hwnd = unsafe {
        CreateWindowExW(
            0,
            class.as_ptr(),
            std::ptr::null(),
            0,
            0,
            0,
            0,
            0,
            HWND_MESSAGE,
            std::ptr::null_mut(),
            hinstance,
            std::ptr::null(),
        )
    };
    if hwnd.is_null() {
        let _ = tx.send(Err(format!("CreateWindowExW failed: {}", std::io::Error::last_os_error())));
        return;
    }
    if !register(hwnd) {
        let err = std::io::Error::last_os_error();
        // SAFETY: our own window.
        unsafe { DestroyWindow(hwnd) };
        let _ = tx.send(Err(format!("RegisterRawInputDevices failed: {err}")));
        return;
    }
    // SAFETY: the timer posts WM_TIMER to this thread's own window.
    unsafe { SetTimer(hwnd, OWNER_TIMER, OWNER_CHECK_MS, None) };
    let _ = tx.send(Ok(()));
    let mut retries = 0;
    // SAFETY: a zeroed MSG is what GetMessageW fills.
    let mut msg: MSG = unsafe { std::mem::zeroed() };
    // SAFETY: a message loop for our own window only.
    while unsafe { GetMessageW(&mut msg, hwnd, 0, 0) } > 0 {
        if msg.message == WM_TIMER && msg.wParam == OWNER_TIMER {
            if !still_ours(hwnd) && retries < OWNER_RETRIES {
                retries += 1;
                crate::say(
                    Level::Warn,
                    &format!("another component took the raw mouse input: registering again ({retries}/{OWNER_RETRIES})"),
                );
                register(hwnd);
            }
            continue;
        }
        // SAFETY: a message for our window.
        unsafe { DispatchMessageW(&msg) };
    }
    // SAFETY: our own timer and window.
    unsafe {
        KillTimer(hwnd, OWNER_TIMER);
        DestroyWindow(hwnd);
    }
}

// ---- The window and the cursor ----

/// The foreground window if it belongs to this process.
pub fn our_foreground_window() -> Option<HWND> {
    // SAFETY: plain queries.
    unsafe {
        let hwnd = GetForegroundWindow();
        if hwnd.is_null() {
            return None;
        }
        let mut pid = 0;
        GetWindowThreadProcessId(hwnd, &mut pid);
        (pid == GetCurrentProcessId()).then_some(hwnd)
    }
}

/// The windows subclassed so far: (window, the procedure it had).
const MAX_SUBCLASSED: usize = 4;
static SUBCLASSED: [(AtomicUsize, AtomicUsize); MAX_SUBCLASSED] =
    [const { (AtomicUsize::new(0), AtomicUsize::new(0)) }; MAX_SUBCLASSED];
/// The cursor is hidden over the client area of a subclassed window.
static HIDE_CURSOR: AtomicBool = AtomicBool::new(false);

fn previous_proc(hwnd: HWND) -> usize {
    SUBCLASSED
        .iter()
        .find(|(w, _)| w.load(Ordering::Acquire) == hwnd as usize)
        .map_or(0, |(_, prev)| prev.load(Ordering::Acquire))
}

/// Our window procedure: no cursor over the client area while captured;
/// everything else goes to the procedure the window had.
unsafe extern "system" fn subclass_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if msg == WM_SETCURSOR && (lparam & 0xFFFF) as u32 == HTCLIENT && HIDE_CURSOR.load(Ordering::Relaxed) {
        // SAFETY: on the window's thread; no cursor.
        unsafe { SetCursor(std::ptr::null_mut()) };
        return 1;
    }
    let prev = previous_proc(hwnd);
    if msg == WM_NCDESTROY {
        for (w, _) in &SUBCLASSED {
            if w.load(Ordering::Acquire) == hwnd as usize {
                w.store(0, Ordering::Release);
            }
        }
    }
    if prev == 0 {
        // SAFETY: the system's default handling.
        return unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) };
    }
    // SAFETY: `prev` is the window's procedure as `GetWindowLongPtrW` gave it
    // (`CallWindowProcW` takes it whether it was an ANSI or a Unicode one).
    unsafe {
        let prev = std::mem::transmute::<usize, WNDPROC>(prev);
        CallWindowProcW(prev, hwnd, msg, wparam, lparam)
    }
}

/// Puts our procedure on `hwnd` (once); `false` if it could not.
fn subclass(hwnd: HWND) -> bool {
    if previous_proc(hwnd) != 0 {
        return true;
    }
    let Some(slot) = SUBCLASSED.iter().find(|(w, _)| w.load(Ordering::Acquire) == 0) else { return false };
    // SAFETY: a window of this process; the old procedure is stored before
    // ours is set, so a message that arrives at once can be passed on.
    unsafe {
        let old = GetWindowLongPtrW(hwnd, GWLP_WNDPROC);
        if old == 0 {
            return false;
        }
        slot.1.store(old as usize, Ordering::Release);
        slot.0.store(hwnd as usize, Ordering::Release);
        let set = SetWindowLongPtrW(hwnd, GWLP_WNDPROC, subclass_proc as *const () as usize as isize);
        if set == 0 {
            slot.0.store(0, Ordering::Release);
            return false;
        }
        if set != old {
            // Changed between the two calls: pass on to what was really there.
            slot.1.store(set as usize, Ordering::Release);
        }
    }
    true
}

/// How often (polls) the clip is looked at again while captured.
const CLIP_CHECK_EVERY: u32 = 16;

/// The cursor: hidden and held in the window while captured.
#[derive(Default)]
pub struct Cursor {
    hidden: bool,
    clipped: bool,
    window: usize,
    /// Polls until the clip is looked at again.
    until_check: u32,
    warned: bool,
}

/// The window's client area as a screen rectangle, a pixel in from each edge.
fn client_clip(hwnd: HWND) -> Option<RECT> {
    let mut rect = RECT { left: 0, top: 0, right: 0, bottom: 0 };
    // SAFETY: plain queries on a window of this process.
    unsafe {
        if GetClientRect(hwnd, &mut rect) == 0 {
            return None;
        }
        let mut tl = POINT { x: rect.left, y: rect.top };
        let mut br = POINT { x: rect.right, y: rect.bottom };
        let corners = ClientToScreen(hwnd, &mut tl) != 0 && ClientToScreen(hwnd, &mut br) != 0;
        if !corners || br.x - tl.x <= 4 || br.y - tl.y <= 4 {
            return None;
        }
        Some(RECT { left: tl.x + 1, top: tl.y + 1, right: br.x - 1, bottom: br.y - 1 })
    }
}

fn same_rect(a: &RECT, b: &RECT) -> bool {
    (a.left, a.top, a.right, a.bottom) == (b.left, b.top, b.right, b.bottom)
}

impl Cursor {
    /// Called every poll: `hwnd` the title's window and `captured` whether
    /// the mouse is the look's now. Hides the cursor and clips it to the
    /// client area while captured; gives both back otherwise.
    pub fn apply(&mut self, hwnd: Option<HWND>, captured: bool) {
        let Some(hwnd) = hwnd.filter(|_| captured) else {
            self.release();
            return;
        };
        let fresh = self.window != hwnd as usize;
        if fresh {
            self.window = hwnd as usize;
            if subclass(hwnd) {
                HIDE_CURSOR.store(true, Ordering::Relaxed);
                self.hidden = true;
                // Have the window ask for its cursor again now, not at the next move.
                // SAFETY: a message to a window of this process.
                unsafe { PostMessageW(hwnd, WM_SETCURSOR, hwnd as usize, HTCLIENT as isize) };
            } else if !self.warned {
                self.warned = true;
                crate::say(Level::Warn, "the cursor could not be hidden: the window's procedure was not replaced");
            }
        }
        self.until_check = self.until_check.saturating_sub(1);
        if fresh || self.until_check == 0 {
            self.clip(hwnd, fresh);
            self.until_check = CLIP_CHECK_EVERY;
        }
    }

    /// Clips the cursor to the client area; again if Windows dropped it, or
    /// the window moved. `centre` also puts the cursor in the middle first.
    fn clip(&mut self, hwnd: HWND, centre: bool) {
        let Some(want) = client_clip(hwnd) else { return };
        let mut now = RECT { left: 0, top: 0, right: 0, bottom: 0 };
        // SAFETY: plain calls; the cursor is held to a window of this process.
        unsafe {
            if centre {
                SetCursorPos(want.left + (want.right - want.left) / 2, want.top + (want.bottom - want.top) / 2);
            }
            if !self.clipped || GetClipCursor(&mut now) == 0 || !same_rect(&now, &want) {
                self.clipped = ClipCursor(&want) != 0;
            }
        }
    }

    /// Shows the cursor and frees it.
    pub fn release(&mut self) {
        let hwnd = std::mem::take(&mut self.window) as HWND;
        if self.hidden {
            HIDE_CURSOR.store(false, Ordering::Relaxed);
            self.hidden = false;
            if !hwnd.is_null() {
                // SAFETY: a message to a window of this process (a stale handle just fails).
                unsafe { PostMessageW(hwnd, WM_SETCURSOR, hwnd as usize, HTCLIENT as isize) };
            }
        }
        if self.clipped {
            // SAFETY: lets the cursor go.
            unsafe { ClipCursor(std::ptr::null()) };
            self.clipped = false;
        }
        self.until_check = 0;
    }
}

/// Drops the counts, clicks and wheel notches gathered so far.
pub fn reset_motion() {
    look::clear_motion();
    LATCH.clear();
    clear_wheel();
}
