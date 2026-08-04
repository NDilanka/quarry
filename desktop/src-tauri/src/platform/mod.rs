//! The one place OS differences live.
//!
//! ORCHESTRATOR-OWNED FILE. Implementation agents must NOT modify it — they
//! implement the trait in their own platform file.
//!
//! CONTRACT: every OS-specific behaviour goes behind `PlatformOps`. There must
//! be no `#[cfg(target_os = ...)]` anywhere else in the crate. When a platform
//! genuinely cannot do something, it says so through `capabilities()` rather
//! than silently doing nothing — that honesty is a product requirement, not a
//! nicety (see ARCHITECTURE.md).

use quarry_core::types::{Capabilities, PanelMode};

pub mod windows;

/// Identifies the app that was in front before we showed the panel, so focus
/// can be handed back exactly where it came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ForegroundHandle(pub isize);

#[derive(Debug, Clone, Default)]
pub struct ForegroundApp {
    /// Process name, e.g. `Code.exe`. Free and permissionless on Windows.
    pub app: Option<String>,
    /// Window title. `None` on macOS without Screen Recording, and on GNOME
    /// Wayland. Degrade silently — never prompt for a permission the user did
    /// not ask for a feature that needs it.
    pub title: Option<String>,
}

pub type PlatformResult<T> = Result<T, String>;

pub trait PlatformOps: Send + Sync {
    /// Which window is in front right now. Called BEFORE showing the panel so
    /// `restore_foreground` can put the user back where they were.
    fn remember_foreground(&self) -> Option<ForegroundHandle>;

    /// Return focus to a previously remembered window.
    ///
    /// On Windows this is subject to the foreground-lock rules and generally
    /// needs the `AttachThreadInput` dance — a plain `SetForegroundWindow` is
    /// silently ignored when the caller does not own the foreground.
    fn restore_foreground(&self, h: ForegroundHandle) -> PlatformResult<()>;

    /// Identify the frontmost app for capture provenance (F5).
    fn foreground_app(&self) -> ForegroundApp;

    /// Switch the panel between the two window modes.
    ///
    /// These are genuinely different APIs, and conflating them is why
    /// "always on top" is broken in most apps:
    ///   `Normal`    — takes focus so the user can type into it.
    ///   `PinnedHud` — `WS_EX_NOACTIVATE`; floats above everything and can
    ///                 NEVER take focus.
    ///
    /// Apply this programmatically, not from tauri.conf.json: the config-file
    /// form of `focus: false` has a known Windows startup bug upstream.
    fn set_panel_mode(&self, window: &tauri::WebviewWindow, mode: PanelMode) -> PlatformResult<()>;

    /// Hide from the taskbar and Alt-Tab (F24) via `WS_EX_TOOLWINDOW`.
    ///
    /// Do not assume Tauri's `skip_taskbar` does this — reading tao's Windows
    /// backend suggests it may not map to `WS_EX_TOOLWINDOW` at all. Verify
    /// with the UI harness (`scripts/ui/`) rather than trusting the call.
    fn set_skip_taskbar(&self, window: &tauri::WebviewWindow, skip: bool) -> PlatformResult<()>;

    /// Per-window opacity for pinned-HUD mode. Requires `WS_EX_LAYERED`.
    fn set_opacity(&self, window: &tauri::WebviewWindow, opacity: f32) -> PlatformResult<()>;

    /// Apply or clear the translucent window backdrop.
    ///
    /// Returns Ok(false) when the OS cannot honour it, so the caller can leave the
    /// panel opaque rather than shipping a setting that silently does nothing.
    #[allow(dead_code)]
    fn set_backdrop(&self, window: &tauri::WebviewWindow, enabled: bool) -> PlatformResult<bool>;

    /// Clip the window to a rounded rectangle.
    ///
    /// Required because a DWM backdrop is painted across the whole window rect,
    /// underneath the webview — CSS `border-radius` cannot clip a system-drawn
    /// surface, so the corners render square however the panel is styled.
    /// `radius` is in CSS pixels; the implementation scales it by the window's
    /// DPI factor.
    ///
    /// Retained for future use when the acrylic backdrop trade-off is revisited.
    #[allow(dead_code)]
    fn set_rounded_region(&self, window: &tauri::WebviewWindow, radius: f64) -> PlatformResult<()>;

    /// The user's OS accent colour as `#RRGGBB`. Falls back to `#007AFF`.
    ///
    /// The reference app follows the OS accent (see COPPER-THEME.md §6), and
    /// Quarry does the same — it drives the selection ring, the checked
    /// circle, the composer focus ring and the text caret.
    fn accent_color(&self) -> String;

    /// What this OS and session honestly support. The UI reads this and hides
    /// or annotates controls it cannot honor.
    fn capabilities(&self) -> Capabilities;
}

/// The implementation for the current OS.
pub fn current() -> Box<dyn PlatformOps> {
    #[cfg(target_os = "windows")]
    {
        Box::new(windows::WindowsPlatform::new())
    }
    // macOS lands in Wave 6 (needs tauri-nspanel), Linux in Wave 7.
    #[cfg(not(target_os = "windows"))]
    {
        compile_error!("only Windows is implemented; macOS is Wave 6 and Linux is Wave 7")
    }
}
