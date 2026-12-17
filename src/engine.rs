//! Click engine: a dedicated click thread plus a hotkey (macro) thread.
//! The UI only flips atomics; it never clicks or waits.

use crate::config::{Button, MAX_CPS, MIN_CPS};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{CloseHandle, HANDLE, LPARAM, WPARAM};
use windows::Win32::Media::{timeBeginPeriod, timeEndPeriod};
use windows::Win32::System::Threading::{
    ABOVE_NORMAL_PRIORITY_CLASS, CREATE_WAITABLE_TIMER_HIGH_RESOLUTION, CreateWaitableTimerExW,
    GetCurrentProcess, GetCurrentThread, GetCurrentThreadId, NORMAL_PRIORITY_CLASS,
    SetPriorityClass, SetThreadPriority, SetWaitableTimer, THREAD_PRIORITY_ABOVE_NORMAL,
    THREAD_PRIORITY_NORMAL, WaitForSingleObject,
};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

const TIMER_ALL_ACCESS: u32 = 0x1F0003;
/// Only this much of each interval is ever busy-waited.
const SPIN_TAIL: Duration = Duration::from_micros(300);
/// Wake at least this often while waiting so a stop request is honoured quickly.
const MAX_SLICE: Duration = Duration::from_millis(25);

pub struct Shared {
    pub active: AtomicBool,
    pub cps: AtomicU32,
    pub click_priority: AtomicBool,
    pub button: AtomicU32, // 0 left, 1 right, 2 middle
    pub clicks: AtomicU64,
    pub hotkey_ok: AtomicBool,
    /// When set, the schedule runs but no mouse input is injected (tests / safe checks).
    pub dry_run: AtomicBool,
    /// Auto-stop after this many seconds of continuous clicking (0 = disabled).
    pub failsafe_secs: AtomicU32,
    /// True when the last run was stopped by the fail-safe.
    pub tripped: AtomicBool,
    hotkey_thread: AtomicU32,
    gate: (Mutex<()>, Condvar),
}

impl Shared {
    pub fn new(cps: u32, priority: bool, button: Button) -> Arc<Self> {
        Arc::new(Self {
            active: AtomicBool::new(false),
            cps: AtomicU32::new(cps.clamp(MIN_CPS, MAX_CPS)),
            click_priority: AtomicBool::new(priority),
            button: AtomicU32::new(button as u32),
            clicks: AtomicU64::new(0),
            hotkey_ok: AtomicBool::new(false),
            dry_run: AtomicBool::new(false),
            failsafe_secs: AtomicU32::new(10),
            tripped: AtomicBool::new(false),
            hotkey_thread: AtomicU32::new(0),
            gate: (Mutex::new(()), Condvar::new()),
        })
    }

    pub fn set_active(&self, on: bool) {
        if on {
            self.tripped.store(false, Relaxed);
        }
        self.active.store(on, Relaxed);
        self.gate.1.notify_all();
    }

    pub fn toggle(&self) {
        self.set_active(!self.active.load(Relaxed));
    }

    /// Ask the hotkey thread to (re)register the macro key.
    pub fn rebind(&self, vk: u32) {
        let tid = self.hotkey_thread.load(Relaxed);
        if tid != 0 {
            unsafe {
                let _ = PostThreadMessageW(tid, WM_APP, WPARAM(vk as usize), LPARAM(0));
            }
        }
    }
}

pub fn start(shared: Arc<Shared>, vk: u32) {
    let s = shared.clone();
    std::thread::Builder::new()
        .name("click-loop".into())
        .spawn(move || click_loop(s))
        .expect("spawn click thread");
    let s = shared.clone();
    std::thread::Builder::new()
        .name("hotkey".into())
        .spawn(move || hotkey_loop(s, vk))
        .expect("spawn hotkey thread");
}

const HOTKEY_ID: i32 = 1;

fn hotkey_loop(shared: Arc<Shared>, vk: u32) {
    unsafe {
        // Force creation of this thread's message queue before publishing its id.
        let mut msg = MSG::default();
        let _ = PeekMessageW(&mut msg, None, WM_USER, WM_USER, PM_NOREMOVE);
        shared.hotkey_thread.store(GetCurrentThreadId(), Relaxed);
        let register = |vk: u32| -> bool {
            let _ = UnregisterHotKey(None, HOTKEY_ID);
            RegisterHotKey(None, HOTKEY_ID, MOD_NOREPEAT, vk).is_ok()
        };
        shared.hotkey_ok.store(register(vk), Relaxed);
        // GetMessage blocks: zero CPU while idle.
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            match msg.message {
                WM_HOTKEY => shared.toggle(),
                WM_APP => shared
                    .hotkey_ok
                    .store(register(msg.wParam.0 as u32), Relaxed),
                _ => {}
            }
        }
    }
}

struct Timer(HANDLE);

impl Timer {
    fn new() -> Option<Self> {
        unsafe {
            CreateWaitableTimerExW(
                None,
                None,
                CREATE_WAITABLE_TIMER_HIGH_RESOLUTION,
                TIMER_ALL_ACCESS,
            )
            .ok()
            .map(Timer)
        }
    }

    /// Sleep (without burning CPU) for `d`.
    fn sleep(&self, d: Duration) {
        let due = -((d.as_nanos() / 100) as i64).max(1);
        unsafe {
            if SetWaitableTimer(self.0, &due, 0, None, None, false).is_ok() {
                let _ = WaitForSingleObject(self.0, 1000);
            } else {
                std::thread::sleep(d);
            }
        }
    }
}

impl Drop for Timer {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}

/// Sleeps until `target`; only the final SPIN_TAIL is spun. Returns false if
/// clicking was switched off while waiting.
fn wait_until(
    shared: &Shared,
    timer: &Option<Timer>,
    target: Instant,
    stop_at: Option<Instant>,
) -> bool {
    loop {
        if !shared.active.load(Relaxed) {
            return false;
        }
        let now = Instant::now();
        if stop_at.is_some_and(|s| now >= s) {
            // Fail-safe: stop clicking; the idle path releases Click Priority boosts.
            shared.tripped.store(true, Relaxed);
            shared.active.store(false, Relaxed);
            return false;
        }
        if now >= target {
            return true;
        }
        let remaining = target - now;
        if remaining > SPIN_TAIL {
            let slice = (remaining - SPIN_TAIL).min(MAX_SLICE);
            match timer {
                Some(t) => t.sleep(slice),
                None => std::thread::sleep(slice),
            }
        } else {
            std::hint::spin_loop();
        }
    }
}

fn send_clicks(button: u32, n: usize) {
    let (down, up) = match button {
        1 => (MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP),
        2 => (MOUSEEVENTF_MIDDLEDOWN, MOUSEEVENTF_MIDDLEUP),
        _ => (MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP),
    };
    let mk = |flags| INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT {
                dx: 0,
                dy: 0,
                mouseData: 0,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    };
    // Press/release pairs for the whole batch go out in one SendInput call.
    let mut inputs = Vec::with_capacity(n * 2);
    for _ in 0..n {
        inputs.push(mk(down));
        inputs.push(mk(up));
    }
    unsafe {
        SendInput(&inputs, std::mem::size_of::<INPUT>() as i32);
    }
}

/// Applies / reverts the Click Priority boost. Idempotent per state change.
fn apply_fast(on: bool, applied: &mut bool) {
    if on == *applied {
        return;
    }
    unsafe {
        if on {
            timeBeginPeriod(1);
            let _ = SetPriorityClass(GetCurrentProcess(), ABOVE_NORMAL_PRIORITY_CLASS);
            let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_ABOVE_NORMAL);
        } else {
            let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_NORMAL);
            let _ = SetPriorityClass(GetCurrentProcess(), NORMAL_PRIORITY_CLASS);
            timeEndPeriod(1);
        }
    }
    *applied = on;
}

fn click_loop(shared: Arc<Shared>) {
    let timer = Timer::new();
    let mut fast_applied = false;
    loop {
        // Idle: block on the condvar (no polling, no CPU).
        {
            let (lock, cv) = &shared.gate;
            let mut g = lock.lock().unwrap();
            while !shared.active.load(Relaxed) {
                if fast_applied {
                    apply_fast(false, &mut fast_applied); // drop boosts while idle
                }
                g = cv.wait_timeout(g, Duration::from_millis(500)).unwrap().0;
            }
        }
        apply_fast(shared.click_priority.load(Relaxed), &mut fast_applied);
        let mut next = Instant::now();
        let (mut win_cps, mut win_start, mut win_sent) = (0u32, next, 0u64);
        let limit = shared.failsafe_secs.load(Relaxed);
        let stop_at = (limit > 0).then(|| next + Duration::from_secs(limit as u64));
        while shared.active.load(Relaxed) {
            let cps = shared.cps.load(Relaxed).clamp(MIN_CPS, MAX_CPS);
            // Above 1000 CPS: one tick per ms carrying a batch of clicks, so the thread sleeps instead of spinning.
            // The batch is sized by clicks owed so far, so a late wake-up is caught up instead of lost.
            let nominal = cps.div_ceil(1000) as u64;
            let interval = Duration::from_secs_f64(nominal as f64 / cps as f64);
            if !wait_until(&shared, &timer, next, stop_at) {
                break;
            }
            if cps != win_cps || win_start.elapsed() >= Duration::from_secs(1) {
                win_cps = cps;
                win_start = Instant::now();
                win_sent = 0;
            }
            let batch = if nominal > 1 {
                let owed = (win_start.elapsed().as_secs_f64() * cps as f64) as u64;
                owed.saturating_sub(win_sent)
                    .clamp(nominal, (cps / 20) as u64)
            } else {
                1
            };
            win_sent += batch;
            if !shared.dry_run.load(Relaxed) {
                send_clicks(shared.button.load(Relaxed), batch as usize);
            }
            shared.clicks.fetch_add(batch, Relaxed);
            next += interval;
            // If we fell behind (e.g. system stall), resync instead of bursting.
            let now = Instant::now();
            if now > next + interval * 2 {
                next = now + interval;
            }
            // Follow Click Priority changes made in the UI while running.
            apply_fast(shared.click_priority.load(Relaxed), &mut fast_applied);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Dry-run (no input injected): the schedule must hit the target rate.
    #[test]
    fn dry_run_rate_is_accurate() {
        let s = Shared::new(100, true, Button::Left);
        s.dry_run.store(true, Relaxed);
        let s2 = s.clone();
        std::thread::spawn(move || click_loop(s2));
        s.set_active(true);
        std::thread::sleep(Duration::from_millis(1000));
        s.set_active(false);
        let n = s.clicks.load(Relaxed);
        assert!((90..=105).contains(&n), "clicks in 1s at 100 CPS: {n}");
    }

    #[test]
    fn high_rate_is_batched() {
        let s = Shared::new(MAX_CPS, false, Button::Left);
        s.dry_run.store(true, Relaxed);
        let s2 = s.clone();
        std::thread::spawn(move || click_loop(s2));
        s.set_active(true);
        std::thread::sleep(Duration::from_millis(1000));
        s.set_active(false);
        let n = s.clicks.load(Relaxed);
        let want = MAX_CPS as u64;
        assert!(
            (want * 9 / 10..=want * 21 / 20).contains(&n),
            "clicks in 1s at {MAX_CPS} CPS: {n}"
        );
    }

    #[test]
    fn failsafe_stops_clicking() {
        let s = Shared::new(100, false, Button::Left);
        s.dry_run.store(true, Relaxed);
        s.failsafe_secs.store(1, Relaxed);
        let s2 = s.clone();
        std::thread::spawn(move || click_loop(s2));
        s.set_active(true);
        std::thread::sleep(Duration::from_millis(1500));
        assert!(!s.active.load(Relaxed) && s.tripped.load(Relaxed));
        let n = s.clicks.load(Relaxed);
        std::thread::sleep(Duration::from_millis(200));
        assert_eq!(
            n,
            s.clicks.load(Relaxed),
            "clicks continued after fail-safe"
        );
    }
}
