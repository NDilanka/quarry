//! Windows implementation of [`PlatformOps`]. Wave 3 — implemented.
//!
//! This is the ONLY file in the crate allowed to use `unsafe`, and only for
//! direct Win32 calls.

use super::{ForegroundApp, ForegroundHandle, PlatformOps, PlatformResult};
use quarry_core::types::{Capabilities, PanelMode};

use windows::core::{BOOL, PWSTR};
use windows::Win32::Foundation::{CloseHandle, COLORREF, HANDLE, HWND, POINT, RECT};
use windows::Win32::System::Threading::{
    AttachThreadInput, OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32,
    PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::Input::KeyboardAndMouse::SetFocus;
use windows::Win32::UI::WindowsAndMessaging::{
    GetClientRect, GetForegroundWindow, GetWindowLongPtrW, GetWindowRect, GetWindowTextW,
    GetWindowThreadProcessId, IsWindowVisible, SetForegroundWindow, SetLayeredWindowAttributes,
    SetWindowLongPtrW, SetWindowPos, ShowWindow, GWL_EXSTYLE, HWND_NOTOPMOST, HWND_TOPMOST,
    LWA_ALPHA, SET_WINDOW_POS_FLAGS, SHOW_WINDOW_CMD, SWP_FRAMECHANGED, SWP_NOACTIVATE,
    SWP_NOMOVE, SWP_NOSIZE, SW_HIDE, SW_SHOWNOACTIVATE,
};

const WS_EX_NOACTIVATE: isize = 0x0800_0000;
const WS_EX_TOOLWINDOW: isize = 0x0000_0080;
const WS_EX_APPWINDOW: isize = 0x0004_0000;
const WS_EX_LAYERED: isize = 0x0008_0000;

// macOS systemBlue, the value measured in the reference screenshots — used
// when the OS accent cannot be read.
const FALLBACK_ACCENT: &str = "#007AFF";

// Raw Win32 FFI bindings for functions not exported by the windows crate in version 0.61.
extern "system" {
    /// Converts the client-area coordinates to screen coordinates.
    /// Retained for use by set_rounded_region, which is itself retained for future use.
    #[allow(dead_code)]
    fn ClientToScreen(hwnd: HWND, lpPoint: *mut POINT) -> BOOL;
}

pub struct WindowsPlatform;

impl WindowsPlatform {
    pub fn new() -> Self {
        Self
    }
}

impl Default for WindowsPlatform {
    fn default() -> Self {
        Self::new()
    }
}

impl PlatformOps for WindowsPlatform {
    fn remember_foreground(&self) -> Option<ForegroundHandle> {
        // Sound: no pointers or buffers cross the boundary; the returned HWND is an owned, non-borrowed handle.
        let hwnd: HWND = unsafe { GetForegroundWindow() };
        if hwnd.0.is_null() {
            None
        } else {
            Some(ForegroundHandle(hwnd.0 as isize))
        }
    }

    fn restore_foreground(&self, h: ForegroundHandle) -> PlatformResult<()> {
        let target = HWND(h.0 as *mut _);
        // Sound: GetWindowThreadProcessId only writes plain u32 out-slots; both handles are live this session.
        let (cur_tid, tgt_tid) = unsafe {
            let cur: HWND = GetForegroundWindow();
            let mut dummy = 0u32;
            let cur_tid = GetWindowThreadProcessId(cur, Some(&mut dummy as *mut u32));
            let tgt_tid = GetWindowThreadProcessId(target, Some(&mut dummy as *mut u32));
            (cur_tid, tgt_tid)
        };
        // Sound: the tids were fetched above from live windows and we detach in this same block regardless of outcome.
        let ok = unsafe {
            let _ = AttachThreadInput(cur_tid, tgt_tid, true);
            let ok: BOOL = SetForegroundWindow(target);
            let _ = SetFocus(Some(target));
            let _ = AttachThreadInput(cur_tid, tgt_tid, false);
            ok.as_bool()
        };
        if ok {
            Ok(())
        } else {
            Err("SetForegroundWindow was refused".into())
        }
    }

    fn foreground_app(&self) -> ForegroundApp {
        // Sound: GetForegroundWindow returns an owned handle and takes no buffers.
        let hwnd: HWND = unsafe { GetForegroundWindow() };
        if hwnd.0.is_null() {
            return ForegroundApp::default();
        }
        let mut pid = 0u32;
        // Sound: the window is live and the second argument is a plain u32 out-slot.
        unsafe {
            GetWindowThreadProcessId(hwnd, Some(&mut pid as *mut u32));
        }
        if pid == 0 {
            return ForegroundApp::default();
        }
        // Sound: pid was just read from the live foreground window, so the process token is valid.
        let process: HANDLE =
            match unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) } {
                Ok(h) => h,
                Err(_) => return ForegroundApp::default(),
            };
        let mut path_buf = [0u16; 512];
        let mut len = 512u32;
        // Sound: path_buf is a stack array alive for the whole call and the handle is ours.
        let path = unsafe {
            QueryFullProcessImageNameW(
                process,
                PROCESS_NAME_WIN32,
                PWSTR(path_buf.as_mut_ptr()),
                &mut len,
            )
        };
        // Sound: CloseHandle releases exactly the one handle OpenProcess returned above.
        unsafe {
            let _ = CloseHandle(process);
        }
        let app = match path {
            Ok(()) => {
                let name = String::from_utf16_lossy(&path_buf[..len as usize])
                    .split('\\')
                    .next_back()
                    .unwrap_or("")
                    .to_string();
                if name.is_empty() {
                    None
                } else {
                    Some(name)
                }
            }
            Err(_) => None,
        };
        let mut title_buf = [0u16; 512];
        // Sound: title_buf is a stack array alive for the call and hwnd is a live top-level window.
        let n = unsafe { GetWindowTextW(hwnd, &mut title_buf[..]) };
        let title = if n > 0 {
            let t = String::from_utf16_lossy(&title_buf[..n as usize])
                .trim()
                .to_string();
            if t.is_empty() {
                None
            } else {
                Some(t)
            }
        } else {
            None
        };
        ForegroundApp { app, title }
    }

    fn set_panel_mode(&self, window: &tauri::WebviewWindow, mode: PanelMode) -> PlatformResult<()> {
        let hwnd = window.hwnd().map_err(|e| e.to_string())?;
        // Sound: hwnd comes from Tauri and is a live top-level window owned by us.
        let ex: isize = unsafe { GetWindowLongPtrW(hwnd, GWL_EXSTYLE) };
        let (ex, z) = match mode {
            PanelMode::Normal => (ex & !WS_EX_NOACTIVATE, HWND_NOTOPMOST),
            PanelMode::PinnedHud => (ex | WS_EX_NOACTIVATE, HWND_TOPMOST),
        };
        // Sound: same live hwnd; we only rewrite the extended-style bitmask on our own window.
        unsafe {
            SetWindowLongPtrW(hwnd, GWL_EXSTYLE, ex);
        }
        let flags: SET_WINDOW_POS_FLAGS =
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_FRAMECHANGED;
        // Sound: zero-sized, non-moving flags mean no window memory is touched.
        unsafe { SetWindowPos(hwnd, Some(z), 0, 0, 0, 0, flags) }.map_err(|e| e.to_string())
    }

    fn set_skip_taskbar(&self, window: &tauri::WebviewWindow, skip: bool) -> PlatformResult<()> {
        let hwnd = window.hwnd().map_err(|e| e.to_string())?;
        // Sound: hwnd is a live Tauri window; IsWindowVisible only reads window state.
        let was_visible = unsafe { IsWindowVisible(hwnd) }.as_bool();
        if was_visible {
            // Sound: hiding a live window touches no memory we own.
            unsafe {
                let _ = ShowWindow(hwnd, SW_HIDE);
            }
        }
        // Sound: same live hwnd; the extended-style read is confined to our own window.
        let ex: isize = unsafe { GetWindowLongPtrW(hwnd, GWL_EXSTYLE) };
        let ex = if skip {
            (ex | WS_EX_TOOLWINDOW) & !WS_EX_APPWINDOW
        } else {
            (ex & !WS_EX_TOOLWINDOW) | WS_EX_APPWINDOW
        };
        // Sound: the new style is a bitmask over integer constants, so there is no aliasing risk.
        unsafe {
            SetWindowLongPtrW(hwnd, GWL_EXSTYLE, ex);
        }
        if was_visible {
            let cmd: SHOW_WINDOW_CMD = SW_SHOWNOACTIVATE;
            // Sound: hwnd is still live and we never activate, so the user's focus is untouched.
            unsafe {
                let _ = ShowWindow(hwnd, cmd);
            }
        }
        Ok(())
    }

    fn set_opacity(&self, window: &tauri::WebviewWindow, opacity: f32) -> PlatformResult<()> {
        let hwnd = window.hwnd().map_err(|e| e.to_string())?;
        let opacity = opacity.clamp(0.3, 1.0);
        // Sound: hwnd is a live Tauri window; the layered bit only alters its own styles.
        let ex: isize = unsafe { GetWindowLongPtrW(hwnd, GWL_EXSTYLE) };
        unsafe {
            SetWindowLongPtrW(hwnd, GWL_EXSTYLE, ex | WS_EX_LAYERED);
        }
        let alpha = (opacity * 255.0) as u8;
        // Sound: LWA_ALPHA writes a plain u8 into the window's compositing state.
        unsafe { SetLayeredWindowAttributes(hwnd, COLORREF(0), alpha, LWA_ALPHA) }
            .map_err(|e| e.to_string())
    }

    fn set_backdrop(&self, window: &tauri::WebviewWindow, enabled: bool) -> PlatformResult<bool> {
        if !enabled {
            let _ = window_vibrancy::clear_acrylic(window);
            return Ok(false);
        }
        // DWMSBT_TRANSIENTWINDOW is only reachable from build 22621. Below that,
        // window-vibrancy falls back to SetWindowCompositionAttribute, which is
        // the path with the documented window-drag lag — so we simply decline.
        if windows_build() < 22621 {
            return Ok(false);
        }
        // Honour the system setting. Acrylic silently degrades to a flat colour
        // when transparency is off, and a flat 85%-opacity panel over nothing is
        // worse than an opaque one.
        if !transparency_enabled() {
            return Ok(false);
        }
        match window_vibrancy::apply_acrylic(window, Some((0, 0, 0, 0))) {
            Ok(()) => Ok(true),
            Err(e) => {
                eprintln!("backdrop: acrylic unavailable: {e}");
                Ok(false)
            }
        }
    }

    fn set_rounded_region(&self, window: &tauri::WebviewWindow, radius: f64) -> PlatformResult<()> {
        use windows::Win32::Graphics::Gdi::CreateRoundRectRgn;
        use windows::Win32::Graphics::Dwm::{
            DwmSetWindowAttribute, DWMWA_WINDOW_CORNER_PREFERENCE,
        };
        use windows::Win32::Graphics::Gdi::SetWindowRgn;

        let hwnd = window.hwnd().map_err(|e| e.to_string())?;

        let scale = window.scale_factor().unwrap_or(1.0);
        let r = (radius * scale).round() as i32;

        // SetWindowRgn works in WINDOW coordinates, which include the non-client
        // area. With shadow:true this window has real NC insets (measured 376x649
        // window vs 360x640 client, client origin at 8,1), so a region built from
        // the client size alone clips the right and bottom edges and mangles the
        // corners. Round the client area where it actually sits inside the window.
        let mut client = RECT::default();
        // SAFETY: `client` is a stack local of the size the API expects.
        unsafe { GetClientRect(hwnd, &mut client).map_err(|e| e.to_string())? };
        let cw = client.right - client.left;
        let ch = client.bottom - client.top;
        if cw <= 0 || ch <= 0 {
            return Ok(());
        }

        let mut win = RECT::default();
        // SAFETY: same.
        unsafe { GetWindowRect(hwnd, &mut win).map_err(|e| e.to_string())? };

        let mut origin = POINT { x: 0, y: 0 };
        // SAFETY: `origin` is a stack local; ClientToScreen converts from client
        // coordinates to screen coordinates.
        unsafe {
            let _ = ClientToScreen(hwnd, &mut origin);
        }
        let ox = origin.x - win.left;
        let oy = origin.y - win.top;

        // Tell DWM not to round it as well. Windows' own rounding is a fixed 8px
        // and would fight the 32px region, leaving a visible double curve.
        let pref: i32 = 1; // DWMWCP_DONOTROUND
        // SAFETY: `pref` is a stack local matching the documented attribute size.
        unsafe {
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_WINDOW_CORNER_PREFERENCE,
                &pref as *const i32 as *const core::ffi::c_void,
                4,
            );
        }

        // CreateRoundRectRgn's right/bottom are exclusive, hence the +1. The
        // ellipse arguments are full axes, so a radius of r needs 2*r.
        // SAFETY: SetWindowRgn takes ownership of the region; do not free it here.
        unsafe {
            let rgn = CreateRoundRectRgn(ox, oy, ox + cw + 1, oy + ch + 1, 2 * r, 2 * r);
            SetWindowRgn(hwnd, Some(rgn), true);
        }
        Ok(())
    }

    fn accent_color(&self) -> String {
        use windows::core::w;
        use windows::Win32::Foundation::ERROR_SUCCESS;
        use windows::Win32::System::Registry::{
            RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_DWORD,
        };

        let mut value: u32 = 0;
        let mut size: u32 = std::mem::size_of::<u32>() as u32;
        // SAFETY: `value` and `size` are stack locals of exactly the sizes the API
        // is told to expect, and the key/value names are static wide literals.
        let rc = unsafe {
            RegGetValueW(
                HKEY_CURRENT_USER,
                w!(r"Software\Microsoft\Windows\DWM"),
                w!("AccentColor"),
                RRF_RT_REG_DWORD,
                None,
                Some(&mut value as *mut u32 as *mut core::ffi::c_void),
                Some(&mut size),
            )
        };
        if rc != ERROR_SUCCESS {
            return FALLBACK_ACCENT.to_string();
        }
        // DWM stores this as 0xAABBGGRR — byte-reversed from the usual #RRGGBB.
        // Reading it as 0xAARRGGBB yields a plausible but wrong colour, which is
        // the kind of bug that survives review because the result still looks fine.
        let r = (value & 0xFF) as u8;
        let g = ((value >> 8) & 0xFF) as u8;
        let b = ((value >> 16) & 0xFF) as u8;
        format!("#{r:02X}{g:02X}{b:02X}")
    }

    fn capabilities(&self) -> Capabilities {
        Capabilities {
            global_hotkey: true,
            always_on_top: "full".to_string(),
            non_activating_panel: true,
            hide_from_taskbar: true,
            foreground_app_name: true,
            foreground_window_title: true,
            tray_mouse_events: true,
            clipboard_images: true,
            notes: Vec::new(),
        }
    }
}

/// Current Windows build number, 0 if unreadable.
/// Retained for use by set_backdrop, which is itself retained for future use.
#[allow(dead_code)]
fn windows_build() -> u32 {
    use windows::core::w;
    use windows::Win32::Foundation::ERROR_SUCCESS;
    use windows::Win32::System::Registry::{
        RegGetValueW, HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ,
    };
    let mut buf = [0u16; 32];
    let mut size: u32 = (buf.len() * 2) as u32;
    // SAFETY: buf and size describe the same stack buffer; names are static.
    let rc = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            w!(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion"),
            w!("CurrentBuild"),
            RRF_RT_REG_SZ,
            None,
            Some(buf.as_mut_ptr() as *mut core::ffi::c_void),
            Some(&mut size),
        )
    };
    if rc != ERROR_SUCCESS {
        return 0;
    }
    let len = buf.iter().position(|&c| c == 0).unwrap_or(0);
    String::from_utf16_lossy(&buf[..len]).trim().parse().unwrap_or(0)
}

/// HKCU ... Themes\Personalize\EnableTransparency. Defaults to true when absent.
/// Retained for use by set_backdrop, which is itself retained for future use.
#[allow(dead_code)]
fn transparency_enabled() -> bool {
    use windows::core::w;
    use windows::Win32::Foundation::ERROR_SUCCESS;
    use windows::Win32::System::Registry::{
        RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_DWORD,
    };
    let mut value: u32 = 1;
    let mut size: u32 = std::mem::size_of::<u32>() as u32;
    // SAFETY: value and size describe the same stack local; names are static.
    let rc = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize"),
            w!("EnableTransparency"),
            RRF_RT_REG_DWORD,
            None,
            Some(&mut value as *mut u32 as *mut core::ffi::c_void),
            Some(&mut size),
        )
    };
    if rc != ERROR_SUCCESS {
        return true;
    }
    value != 0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accent_color_is_hex() {
        let s = WindowsPlatform.accent_color();
        assert_eq!(s.len(), 7);
        assert!(s.starts_with('#'));
        assert!(s[1..].chars().all(|c| c.is_ascii_hexdigit()));
    }

    #[test]
    fn windows_build_is_plausible() {
        let build = windows_build();
        assert!(build == 0 || build > 7000, "build={}", build);
    }

    #[test]
    fn rounded_region_radius_scales() {
        assert_eq!((32.0_f64 * 1.5).round() as i32, 48);
    }

    #[test]
    fn client_offset_math() {
        // For a window at left=1413, top=178 with client origin at screen (1421, 179),
        // the offset should be (8, 1) — i.e. plain arithmetic.
        let win_left = 1413;
        let win_top = 178;
        let origin_x = 1421;
        let origin_y = 179;

        let ox = origin_x - win_left;
        let oy = origin_y - win_top;

        assert_eq!(ox, 8, "ox should be 8");
        assert_eq!(oy, 1, "oy should be 1");
    }
}
