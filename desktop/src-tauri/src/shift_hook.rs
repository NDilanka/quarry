//! F2 — double-tap Shift capture, via a `WH_KEYBOARD_LL` hook.
//!
//! This file sits in the input path of EVERY keystroke on the machine, so the
//! rules here are absolute, not stylistic:
//!
//!  1. The callback ALWAYS finishes with `CallNextHookEx` and returns its
//!     result. Quarry observes keys; it never consumes one. Returning anything
//!     else would swallow keystrokes system-wide.
//!  2. The callback does almost nothing: read a vkCode, compare two `Instant`s,
//!     push one zero-sized message. Windows silently removes hooks that exceed
//!     `LowLevelHooksTimeout` (300ms by default), and the capture path alone
//!     sleeps 150ms for the clipboard.
//!  3. The capture therefore runs on a separate worker thread.
//!  4. Nothing may unwind into the callback, so its body is wrapped in
//!     `catch_unwind` and the hook is chained even on panic.
//!  5. The hook is installed and unhooked on its own dedicated thread, which is
//!     also where the required message loop runs.
//!
//! `unsafe` is permitted here (this is the desktop crate, not `quarry-core`),
//! and every block carries a soundness comment.

use std::cell::RefCell;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Input::KeyboardAndMouse::{VK_LSHIFT, VK_RSHIFT};
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, GetMessageW, PeekMessageW, PostThreadMessageW, SetWindowsHookExW,
    UnhookWindowsHookEx, KBDLLHOOKSTRUCT, LLKHF_INJECTED, MSG, PM_NOREMOVE, WH_KEYBOARD_LL,
    WM_KEYDOWN, WM_KEYUP, WM_QUIT, WM_SYSKEYDOWN, WM_SYSKEYUP, WM_USER,
};

const VK_LSHIFT_U32: u32 = VK_LSHIFT.0 as u32;
const VK_RSHIFT_U32: u32 = VK_RSHIFT.0 as u32;

// ---------------------------------------------------------------------------
// Public API
// ---------------------------------------------------------------------------

/// The currently installed hook, if any. Only ever touched from the caller's
/// thread (startup or a Tauri command) — never from the hook callback, which
/// must not take a lock another thread might be holding.
static SESSION: Mutex<Option<Session>> = Mutex::new(None);

struct Session {
    /// The hook thread's id, so `stop` can post it a `WM_QUIT`.
    thread_id: u32,
    hook_thread: JoinHandle<()>,
}

/// Install the low-level keyboard hook and run `on_gesture` on a worker thread
/// each time the user double-taps Shift.
///
/// Returns once the hook is actually installed (or has failed to install), so
/// the caller can report a real error to the user. Calling `start` while a
/// hook is already running stops the first one first — it never leaks.
pub fn start<F>(window_ms: u32, on_gesture: F) -> Result<(), String>
where
    F: Fn() + Send + 'static,
{
    let mut session = SESSION.lock().unwrap_or_else(|e| e.into_inner());
    stop_locked(&mut session);

    // Coalescing flag, per session: the callback refuses to queue a second
    // capture while the worker is still running one.
    let busy = Arc::new(AtomicBool::new(false));
    let (tx, rx) = mpsc::channel::<()>();

    // The worker. EVERYTHING expensive happens here: clipboard, vault I/O,
    // the 150ms settle sleep. None of it may ever run in the callback.
    let worker_busy = Arc::clone(&busy);
    std::thread::Builder::new()
        .name("quarry-double-shift-worker".to_string())
        .spawn(move || {
            // Ends when the hook thread drops its sender.
            while rx.recv().is_ok() {
                on_gesture();
                worker_busy.store(false, Ordering::Release);
            }
        })
        .map_err(|e| format!("could not spawn the double-shift worker thread: {e}"))?;

    let (ready_tx, ready_rx) = mpsc::channel::<Result<u32, String>>();
    // A zero-length window would fire on any two taps ever; clamp it.
    let window = Duration::from_millis(u64::from(window_ms.max(1)));
    let hook_thread = std::thread::Builder::new()
        .name("quarry-double-shift-hook".to_string())
        .spawn(move || hook_thread_main(window, tx, busy, &ready_tx))
        .map_err(|e| format!("could not spawn the double-shift hook thread: {e}"))?;

    match ready_rx.recv() {
        Ok(Ok(thread_id)) => {
            *session = Some(Session {
                thread_id,
                hook_thread,
            });
            Ok(())
        }
        Ok(Err(e)) => {
            let _ = hook_thread.join();
            Err(e)
        }
        Err(_) => {
            let _ = hook_thread.join();
            Err("the double-shift hook thread stopped before installing the hook".to_string())
        }
    }
}

/// Unhook and stop the hook thread. Safe to call when nothing is running, and
/// safe to call twice.
pub fn stop() {
    let mut session = SESSION.lock().unwrap_or_else(|e| e.into_inner());
    stop_locked(&mut session);
}

/// Whether the hook is currently installed.
#[allow(dead_code)] // for the Settings UI / a future `get_capabilities` field
pub fn is_running() -> bool {
    SESSION.lock().unwrap_or_else(|e| e.into_inner()).is_some()
}

/// Tear down the running session, if any, with `SESSION` already held.
fn stop_locked(session: &mut Option<Session>) {
    let Some(s) = session.take() else {
        return;
    };
    // Soundness: posts a message to a thread message queue; no pointer or
    // borrow crosses the boundary. The queue is guaranteed to exist because
    // the hook thread forced its creation before publishing its id.
    let posted = unsafe { PostThreadMessageW(s.thread_id, WM_QUIT, WPARAM(0), LPARAM(0)) };
    if let Err(e) = posted {
        // Joining now would block forever on a thread that will never wake.
        eprintln!("shift_hook: could not signal the hook thread to quit: {e}");
        return;
    }
    // The hook thread unhooks itself on the way out, so by the time this join
    // returns the keyboard is provably back to untouched.
    if s.hook_thread.join().is_err() {
        eprintln!("shift_hook: the hook thread panicked while shutting down");
    }
    // The worker is deliberately NOT joined: it may be mid-capture (up to
    // ~600ms) and stopping must feel instant. It exits on its own as soon as
    // that capture finishes, because the sender above has now been dropped.
}

// ---------------------------------------------------------------------------
// The hook thread
// ---------------------------------------------------------------------------

/// Per-thread gesture state.
///
/// Deliberately a thread-local and not a global mutex: a `WH_KEYBOARD_LL`
/// callback runs on the thread that installed the hook, so this is reachable
/// from the callback without ever taking a lock some other thread could be
/// holding — which would stall every keystroke on the machine.
struct Gesture {
    tap: DoubleTap,
    tx: Sender<()>,
    busy: Arc<AtomicBool>,
}

thread_local! {
    static GESTURE: RefCell<Option<Gesture>> = const { RefCell::new(None) };
}

/// Install the hook, publish the thread id, pump messages until `WM_QUIT`,
/// then unhook. Owns the hook for its whole lifetime; `HHOOK` never leaves
/// this thread.
fn hook_thread_main(
    window: Duration,
    tx: Sender<()>,
    busy: Arc<AtomicBool>,
    ready: &Sender<Result<u32, String>>,
) {
    // The state must be in place before the hook can possibly fire.
    GESTURE.with(|cell| {
        *cell.borrow_mut() = Some(Gesture {
            tap: DoubleTap::new(window),
            tx,
            busy,
        });
    });

    // Force this thread's message queue into existence, so the `WM_QUIT` that
    // `stop` posts can never be dropped on the floor as ERROR_INVALID_THREAD_ID.
    // Soundness: writes only into our own stack-owned MSG; PM_NOREMOVE leaves
    // the queue untouched.
    let mut msg = MSG::default();
    unsafe {
        let _ = PeekMessageW(&mut msg, None, WM_USER, WM_USER, PM_NOREMOVE);
    }

    // Soundness: GetModuleHandleW(None) returns a borrowed handle to this
    // process's own executable module, which is alive for the whole process.
    let hmodule = match unsafe { GetModuleHandleW(None) } {
        Ok(h) => h,
        Err(e) => {
            let _ = ready.send(Err(format!(
                "could not get this process's module handle: {e}"
            )));
            clear_gesture();
            return;
        }
    };

    // Soundness: `hook_proc` is a `'static` function in this binary with the
    // exact signature Windows requires, and the module handle keeps that code
    // mapped. The hook is removed below before this thread exits.
    let hhook = match unsafe {
        SetWindowsHookExW(WH_KEYBOARD_LL, Some(hook_proc), Some(hmodule.into()), 0)
    } {
        Ok(h) => h,
        Err(e) => {
            let _ = ready.send(Err(format!(
                "could not install the low-level keyboard hook: {e}"
            )));
            clear_gesture();
            return;
        }
    };

    // Soundness: reads the calling thread's own id; touches no memory.
    let thread_id = unsafe { GetCurrentThreadId() };
    if ready.send(Ok(thread_id)).is_err() {
        // The caller gave up on us; do not leave a hook behind.
        unhook(hhook);
        clear_gesture();
        return;
    }

    // A WH_KEYBOARD_LL hook is serviced by its thread's message loop; without
    // one the callback would never run. Nothing needs dispatching.
    loop {
        // Soundness: `msg` is a live, exclusively borrowed MSG we own.
        let r = unsafe { GetMessageW(&mut msg, None, 0, 0) };
        // 0 is WM_QUIT and -1 is an error; both mean stop pumping and unhook.
        if r.0 <= 0 {
            break;
        }
    }

    unhook(hhook);
    clear_gesture();
}

fn unhook(hhook: windows::Win32::UI::WindowsAndMessaging::HHOOK) {
    // Soundness: `hhook` was installed by this thread, has not been unhooked,
    // and is unhooked exactly once — this is the only call site.
    if let Err(e) = unsafe { UnhookWindowsHookEx(hhook) } {
        eprintln!("shift_hook: UnhookWindowsHookEx failed: {e}");
    }
}

/// Drop the gesture state (and with it the sender that keeps the worker
/// alive) deterministically, rather than waiting for thread-local teardown.
fn clear_gesture() {
    GESTURE.with(|cell| {
        *cell.borrow_mut() = None;
    });
}

// ---------------------------------------------------------------------------
// The callback
// ---------------------------------------------------------------------------

/// The low-level keyboard callback. Runs for EVERY keystroke on the machine.
///
/// The only guarantee that matters: it always ends in `CallNextHookEx` and
/// returns that value, on every path, including panics.
unsafe extern "system" fn hook_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    // `code < 0` means "do not process, just chain" — handled by falling
    // straight through to CallNextHookEx below.
    if code >= 0 {
        // A panic unwinding into a Win32 callback is undefined behaviour. The
        // body is caught here so that even a bug in the gesture logic degrades
        // to "the key still works".
        let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            // Soundness: for `code >= 0` Windows guarantees `lparam` points at
            // a KBDLLHOOKSTRUCT that stays valid for the duration of this call.
            unsafe { observe(wparam.0 as u32, lparam) };
        }));
    }
    // Soundness: the documented way to chain a hook; `None` tells Windows to
    // look the current hook up itself. This value MUST be returned unaltered.
    unsafe { CallNextHookEx(None, code, wparam, lparam) }
}

/// Feed one keyboard event to the gesture state machine. Everything in here is
/// O(1) and allocation-free apart from a single channel send on the rare frame
/// where the gesture actually completes.
///
/// # Safety
/// `lparam` must be the `KBDLLHOOKSTRUCT` pointer Windows passed for an
/// `HC_ACTION` keyboard hook notification.
unsafe fn observe(msg: u32, lparam: LPARAM) {
    let down = msg == WM_KEYDOWN || msg == WM_SYSKEYDOWN;
    let up = msg == WM_KEYUP || msg == WM_SYSKEYUP;
    if (!down && !up) || lparam.0 == 0 {
        return;
    }

    // Soundness: guaranteed non-null and valid for this call by the contract
    // above; read-only, and the reference does not outlive this function.
    let kb = unsafe { &*(lparam.0 as *const KBDLLHOOKSTRUCT) };

    // Ignore keys we synthesized ourselves. `capture::capture_selection`
    // releases Shift with `keybd_event`, and counting that as a tap would let
    // one capture arm the next one.
    if kb.flags.0 & LLKHF_INJECTED.0 != 0 {
        return;
    }

    let key = if up {
        Key::Up(kb.vkCode)
    } else {
        Key::Down(kb.vkCode)
    };
    let now = Instant::now();

    // `try_with` (not `with`) and `try_borrow_mut` (not `borrow_mut`): during
    // thread teardown, or in the impossible case of re-entrancy, this must
    // decline to act rather than panic.
    let _ = GESTURE.try_with(|cell| {
        let Ok(mut slot) = cell.try_borrow_mut() else {
            return;
        };
        let Some(gesture) = slot.as_mut() else {
            return;
        };
        if !gesture.tap.observe(key, now) {
            return;
        }
        // One capture at a time; a queue of them would be worse than a miss.
        if gesture.busy.swap(true, Ordering::AcqRel) {
            return;
        }
        if gesture.tx.send(()).is_err() {
            gesture.busy.store(false, Ordering::Release);
        }
    });
}

// ---------------------------------------------------------------------------
// The gesture itself
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Key {
    Down(u32),
    Up(u32),
}

/// Double-tap-Shift detection, deliberately free of any Win32 type so it can
/// be tested without installing a hook.
struct DoubleTap {
    window: Duration,
    /// When the first tap was released, and which Shift it was. The vkCode is
    /// recorded so a future left/right preference has something to read;
    /// today `Settings` only has a bool, so either Shift counts.
    last_up: Option<(Instant, u32)>,
}

impl DoubleTap {
    fn new(window: Duration) -> Self {
        Self {
            window,
            last_up: None,
        }
    }

    /// Feed one event; returns true exactly on the second qualifying tap.
    fn observe(&mut self, key: Key, now: Instant) -> bool {
        let (vk, is_up) = match key {
            Key::Down(vk) => (vk, false),
            Key::Up(vk) => (vk, true),
        };

        if vk != VK_LSHIFT_U32 && vk != VK_RSHIFT_U32 {
            // Any other key breaks the gesture: `Shift, A, Shift` is someone
            // typing a capital letter, and capturing there would be maddening
            // and nearly impossible for the user to attribute.
            self.last_up = None;
            return false;
        }

        // Key-UP, never key-down: key-down auto-repeats while Shift is held.
        if !is_up {
            return false;
        }

        match self.last_up.take() {
            // `take` already cleared the state, so a third tap starts a fresh
            // pair instead of immediately re-firing.
            Some((prev, _prev_vk)) if now.duration_since(prev) <= self.window => true,
            _ => {
                self.last_up = Some((now, vk));
                false
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{DoubleTap, Key, VK_LSHIFT_U32, VK_RSHIFT_U32};
    use std::time::{Duration, Instant};

    const A: u32 = 0x41;

    fn tap() -> DoubleTap {
        DoubleTap::new(Duration::from_millis(300))
    }

    #[test]
    fn two_taps_inside_the_window_fire() {
        let t0 = Instant::now();
        let mut d = tap();
        assert!(!d.observe(Key::Down(VK_LSHIFT_U32), t0));
        assert!(!d.observe(Key::Up(VK_LSHIFT_U32), t0));
        assert!(!d.observe(Key::Down(VK_LSHIFT_U32), t0 + Duration::from_millis(100)));
        assert!(d.observe(Key::Up(VK_LSHIFT_U32), t0 + Duration::from_millis(120)));
    }

    #[test]
    fn two_taps_outside_the_window_do_not_fire() {
        let t0 = Instant::now();
        let mut d = tap();
        assert!(!d.observe(Key::Up(VK_LSHIFT_U32), t0));
        assert!(!d.observe(Key::Up(VK_LSHIFT_U32), t0 + Duration::from_millis(301)));
    }

    #[test]
    fn typing_a_capital_letter_never_fires() {
        // Shift down, A, Shift up ... then the same again.
        let t0 = Instant::now();
        let mut d = tap();
        assert!(!d.observe(Key::Down(VK_LSHIFT_U32), t0));
        assert!(!d.observe(Key::Down(A), t0 + Duration::from_millis(10)));
        assert!(!d.observe(Key::Up(A), t0 + Duration::from_millis(20)));
        assert!(!d.observe(Key::Up(VK_LSHIFT_U32), t0 + Duration::from_millis(30)));
        assert!(!d.observe(Key::Down(VK_LSHIFT_U32), t0 + Duration::from_millis(40)));
        assert!(!d.observe(Key::Down(A), t0 + Duration::from_millis(50)));
        assert!(!d.observe(Key::Up(A), t0 + Duration::from_millis(60)));
        assert!(!d.observe(Key::Up(VK_LSHIFT_U32), t0 + Duration::from_millis(70)));
    }

    #[test]
    fn a_key_between_two_taps_resets() {
        let t0 = Instant::now();
        let mut d = tap();
        assert!(!d.observe(Key::Up(VK_LSHIFT_U32), t0));
        assert!(!d.observe(Key::Down(A), t0 + Duration::from_millis(10)));
        assert!(!d.observe(Key::Up(VK_LSHIFT_U32), t0 + Duration::from_millis(20)));
    }

    #[test]
    fn a_third_tap_does_not_refire() {
        let t0 = Instant::now();
        let mut d = tap();
        assert!(!d.observe(Key::Up(VK_LSHIFT_U32), t0));
        assert!(d.observe(Key::Up(VK_LSHIFT_U32), t0 + Duration::from_millis(50)));
        assert!(!d.observe(Key::Up(VK_LSHIFT_U32), t0 + Duration::from_millis(100)));
        // ...but a fourth completes the next pair.
        assert!(d.observe(Key::Up(VK_LSHIFT_U32), t0 + Duration::from_millis(150)));
    }

    #[test]
    fn either_shift_counts() {
        let t0 = Instant::now();
        let mut d = tap();
        assert!(!d.observe(Key::Up(VK_LSHIFT_U32), t0));
        assert!(d.observe(Key::Up(VK_RSHIFT_U32), t0 + Duration::from_millis(50)));
    }

    #[test]
    fn holding_shift_down_never_fires() {
        // Key-down repeats while held; only key-up counts.
        let t0 = Instant::now();
        let mut d = tap();
        for i in 0..20 {
            assert!(!d.observe(Key::Down(VK_LSHIFT_U32), t0 + Duration::from_millis(i * 30)));
        }
    }
}
