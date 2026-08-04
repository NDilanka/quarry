//! Selection capture and provenance. STUB — Wave 3.
//!
//! Quarry captures the SELECTION, not the clipboard history, because capture
//! should be curation. We get the selection by saving the clipboard,
//! synthesizing Ctrl+C, reading it, and restoring the original contents — which
//! works identically across native apps, terminals, and Electron apps, and
//! needs no Accessibility permission on Windows.

use crate::platform::PlatformOps;
use quarry_core::types::Provenance;

/// How long to wait for the target app to service the synthesized copy before
/// giving up. Too short loses captures in slow apps; too long is felt as lag.
pub const COPY_SETTLE_MS: u64 = 120;

/// Grab the current selection plus provenance.
///
/// CONTRACT — the clipboard is the user's, not ours:
///  1. save the existing clipboard contents,
///  2. synthesize Ctrl+C,
///  3. read the new contents,
///  4. RESTORE the original contents, even on the error path.
/// Leaving our copy on their clipboard is a bug users will notice immediately.
pub fn capture_selection(
    _app: &tauri::AppHandle,
    _platform: &dyn PlatformOps,
) -> Result<(String, Provenance), String> {
    todo!("Wave 3: capture.rs")
}

/// Provenance for a note typed directly into the composer: the app that was in
/// front before the panel appeared, never the panel itself.
pub fn provenance_of_foreground(_platform: &dyn PlatformOps) -> Provenance {
    todo!("Wave 3: capture.rs")
}

/// Pull the first http(s), `claude://`, or `cursor://` URL out of captured
/// text, for the session-link feature (F6).
pub fn extract_url(_text: &str) -> Option<String> {
    todo!("Wave 3: capture.rs")
}
