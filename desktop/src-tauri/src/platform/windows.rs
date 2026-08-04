//! Windows implementation of [`PlatformOps`]. STUB — Wave 3.
//!
//! This is the ONLY file in the crate allowed to use `unsafe`, and only for
//! direct Win32 calls.

use super::{ForegroundApp, ForegroundHandle, PlatformOps, PlatformResult};
use quarry_core::types::{Capabilities, PanelMode};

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
        todo!("Wave 3: platform/windows.rs")
    }

    fn restore_foreground(&self, _h: ForegroundHandle) -> PlatformResult<()> {
        todo!("Wave 3: platform/windows.rs")
    }

    fn foreground_app(&self) -> ForegroundApp {
        todo!("Wave 3: platform/windows.rs")
    }

    fn set_panel_mode(&self, _window: &tauri::WebviewWindow, _mode: PanelMode) -> PlatformResult<()> {
        todo!("Wave 3: platform/windows.rs")
    }

    fn set_skip_taskbar(&self, _window: &tauri::WebviewWindow, _skip: bool) -> PlatformResult<()> {
        todo!("Wave 3: platform/windows.rs")
    }

    fn set_opacity(&self, _window: &tauri::WebviewWindow, _opacity: f32) -> PlatformResult<()> {
        todo!("Wave 3: platform/windows.rs")
    }

    fn capabilities(&self) -> Capabilities {
        todo!("Wave 3: platform/windows.rs")
    }
}
