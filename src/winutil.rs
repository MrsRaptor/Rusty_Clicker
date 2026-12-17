//! Small Win32 helpers for the overlay window (no injection into other processes).

use windows::Win32::Foundation::{HWND, POINT, RECT};
use windows::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::w;

pub const OVERLAY_TITLE: &str = "RustyClickerOverlay";

pub fn find_overlay() -> Option<HWND> {
    unsafe { FindWindowW(None, w!("RustyClickerOverlay")).ok() }
}

/// Never take keyboard focus from the game and stay out of Alt-Tab / taskbar.
/// Idempotent: winit rewrites the extended style when click-through toggles, so this is re-checked every frame.
pub fn make_no_activate(h: HWND) {
    unsafe {
        let ex = GetWindowLongPtrW(h, GWL_EXSTYLE);
        let add = (WS_EX_NOACTIVATE.0 | WS_EX_TOOLWINDOW.0) as isize;
        if ex & add != add {
            SetWindowLongPtrW(h, GWL_EXSTYLE, ex | add);
        }
    }
}

/// Resize without activating or moving (physical pixels).
pub fn resize(h: HWND, w: i32, ht: i32) {
    unsafe {
        let _ = SetWindowPos(
            h,
            None,
            0,
            0,
            w,
            ht,
            SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE,
        );
    }
}

/// Move the window (physical virtual-screen pixels) without activating it.
pub fn move_to(h: HWND, x: i32, y: i32) {
    unsafe {
        let _ = SetWindowPos(
            h,
            None,
            x,
            y,
            0,
            0,
            SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
        );
    }
}

pub fn rect(h: HWND) -> Option<RECT> {
    let mut r = RECT::default();
    unsafe { GetWindowRect(h, &mut r).ok().map(|_| r) }
}

/// Virtual desktop bounds (all monitors): (left, top, right, bottom).
fn virtual_screen() -> (i32, i32, i32, i32) {
    unsafe {
        let l = GetSystemMetrics(SM_XVIRTUALSCREEN);
        let t = GetSystemMetrics(SM_YVIRTUALSCREEN);
        (
            l,
            t,
            l + GetSystemMetrics(SM_CXVIRTUALSCREEN),
            t + GetSystemMetrics(SM_CYVIRTUALSCREEN),
        )
    }
}

/// Top-right of the primary screen, the default overlay spot.
pub fn default_pos(w: i32) -> [i32; 2] {
    unsafe { [(GetSystemMetrics(SM_CXSCREEN) - w - 24).max(0), 24] }
}

/// Keep a w x h window fully inside the virtual desktop.
pub fn clamp_pos(x: i32, y: i32, w: i32, h: i32) -> [i32; 2] {
    let (l, t, r, b) = virtual_screen();
    [x.clamp(l, (r - w).max(l)), y.clamp(t, (b - h).max(t))]
}

/// True while the left mouse button is held.
pub fn left_down() -> bool {
    unsafe { GetAsyncKeyState(0x01) as u16 & 0x8000 != 0 }
}

/// Current cursor position in screen pixels.
pub fn cursor_pos() -> Option<[i32; 2]> {
    unsafe {
        let mut p = POINT::default();
        GetCursorPos(&mut p).ok().map(|_| [p.x, p.y])
    }
}

/// True if the mouse cursor is inside the window rectangle (works while the window is click-through).
pub fn cursor_over(h: HWND) -> bool {
    unsafe {
        let mut p = POINT::default();
        let mut r = RECT::default();
        GetCursorPos(&mut p).is_ok()
            && GetWindowRect(h, &mut r).is_ok()
            && p.x >= r.left
            && p.x < r.right
            && p.y >= r.top
            && p.y < r.bottom
    }
}
