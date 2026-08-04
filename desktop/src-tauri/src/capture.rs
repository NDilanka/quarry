//! Selection capture and provenance. — Wave 3.
//!
//! Quarry captures the SELECTION, not the clipboard history, because capture
//! should be curation. We get the selection by saving the clipboard,
//! synthesizing Ctrl+C, reading it, and restoring the original contents — which
//! works identically across native apps, terminals, and Electron apps, and
//! needs no Accessibility permission on Windows.

use std::time::Duration;

use tauri_plugin_clipboard_manager::ClipboardExt;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    keybd_event, GetAsyncKeyState, KEYBD_EVENT_FLAGS, KEYEVENTF_KEYUP, VK_CONTROL, VK_LWIN,
    VK_MENU, VK_RWIN, VK_SHIFT,
};

use crate::platform::PlatformOps;
use quarry_core::types::Provenance;

/// How long to wait for the target app to service the synthesized copy before
/// giving up. Too short loses captures in slow apps; too long is felt as lag.
pub const COPY_SETTLE_MS: u64 = 150;

/// Grab the current selection plus provenance.
///
/// CONTRACT — the clipboard is the user's, not ours:
///  1. save the existing clipboard contents,
///  2. synthesize Ctrl+C,
///  3. read the new contents,
///  4. RESTORE the original contents, even on the error path.
///
/// Leaving our copy on their clipboard is a bug users will notice immediately.
pub fn capture_selection(
    app: &tauri::AppHandle,
    platform: &dyn PlatformOps,
) -> Result<(String, Provenance), String> {
    // Record provenance first, before anything below can change focus.
    let fg = platform.foreground_app();
    let cb = app.clipboard();

    // The user's clipboard is theirs. Save it so we can give it back verbatim.
    let saved = cb.read_text().ok();

    wait_for_modifiers_released(400);

    // Synthesize Ctrl+C. This is sound because we are not forcing output into
    // an unexpected consumer: the foreground app is what the user has focused,
    // and a copy of the current selection is exactly what a user-initiated
    // Ctrl+C would do. The clipboard is only borrowed for the COPY_SETTLE_MS
    // window, then restored below.
    unsafe {
        let ctrl = VK_CONTROL.0 as u8;
        keybd_event(ctrl, 0, KEYBD_EVENT_FLAGS(0), 0);
        keybd_event(0x43, 0, KEYBD_EVENT_FLAGS(0), 0);
        keybd_event(0x43, 0, KEYEVENTF_KEYUP, 0);
        keybd_event(ctrl, 0, KEYEVENTF_KEYUP, 0);
    }

    std::thread::sleep(Duration::from_millis(COPY_SETTLE_MS));

    let captured = cb.read_text().ok().unwrap_or_default();

    // Always give the clipboard back — even on the error path. Compute the
    // result first, restore, then return; never `return` between copy and
    // restore.
    let result = if captured.is_empty() || Some(&captured) == saved.as_ref() {
        Err("Nothing selected".to_string())
    } else {
        let provenance = Provenance {
            app: fg.app,
            title: fg.title,
            url: extract_url(&captured),
        };
        Ok((captured, provenance))
    };

    if let Some(s) = saved {
        let _ = cb.write_text(s);
    }

    result
}

/// Wait for the user to let go of the hotkey's modifiers.
///
/// Global shortcuts fire on key PRESS, so the user is still holding Shift
/// (and possibly Alt or Win) when we synthesize Ctrl+C a moment later. The
/// target app would then see Ctrl+Shift+C, which is not copy, and the
/// capture silently returns nothing.
fn wait_for_modifiers_released(timeout_ms: u64) {
    // Soundness: this only reads global key state and writes synthesized
    // key events back to the OS input queue, the same mechanism the Ctrl+C
    // below uses; it touches no other process's memory. The KEYUP synthesis
    // is idempotent and defensive.
    unsafe {
        // Poll until Shift, Alt, and Win are all up. Deliberately do NOT wait
        // on Control: the user holding Ctrl is harmless, since Ctrl is part of
        // the chord we are about to send.
        let deadline = std::time::Instant::now() + Duration::from_millis(timeout_ms);
        loop {
            let any_down = [VK_SHIFT, VK_MENU, VK_LWIN, VK_RWIN]
                .iter()
                .any(|vk| (GetAsyncKeyState(vk.0 as i32) as u16 & 0x8000) != 0);
            if !any_down || std::time::Instant::now() >= deadline {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }

        // Defensively release any modifier that may be stuck (e.g. after a
        // timeout); a stray Shift would otherwise corrupt the copy. Releasing
        // a key that is already up is harmless.
        for vk in [VK_SHIFT, VK_MENU, VK_LWIN, VK_RWIN] {
            keybd_event(vk.0 as u8, 0, KEYEVENTF_KEYUP, 0);
        }
    }
}

/// Provenance for a text typed directly into the composer: the app that was in
/// front before the panel appeared, never the panel itself.
/// Used by the composer path in a later wave; kept because it is the
/// counterpart to capture_selection's provenance handling.
#[allow(dead_code)]
pub fn provenance_of_foreground(platform: &dyn PlatformOps) -> Provenance {
    let fg = platform.foreground_app();
    Provenance {
        app: fg.app,
        title: fg.title,
        url: None,
    }
}

/// Pull the first http(s), `claude://`, or `cursor://` URL out of captured
/// text, for the session-link feature (F6).
pub fn extract_url(text: &str) -> Option<String> {
    for (start, _) in text.char_indices() {
        let rest = &text[start..];
        if !(rest.starts_with("http://")
            || rest.starts_with("https://")
            || rest.starts_with("claude://")
            || rest.starts_with("cursor://"))
        {
            continue;
        }
        // URL ends at the first whitespace.
        let mut end = start;
        for (i, ch) in rest.char_indices() {
            if ch.is_whitespace() {
                end = start + i;
                break;
            }
            end = start + i + ch.len_utf8();
        }
        let mut url = text[start..end].to_string();
        // Trim trailing sentence punctuation that is not part of the URL.
        while let Some(last) = url.pop() {
            match last {
                ')' | ']' | '>' | '"' | '\'' | ',' | '.' | ';' | ':' => continue,
                _ => {
                    url.push(last);
                    break;
                }
            }
        }
        return Some(url);
    }
    None
}

#[cfg(test)]
mod tests {
    use super::extract_url;

    #[test]
    fn plain_https_url() {
        assert_eq!(
            extract_url("see https://example.com/x here"),
            Some("https://example.com/x".to_string())
        );
    }

    #[test]
    fn claude_url() {
        assert_eq!(
            extract_url("claude://claude.ai/chat/abc"),
            Some("claude://claude.ai/chat/abc".to_string())
        );
    }

    #[test]
    fn cursor_url() {
        assert_eq!(
            extract_url("cursor://anysphere.cursor-deeplink/prompt?text=hi"),
            Some("cursor://anysphere.cursor-deeplink/prompt?text=hi".to_string())
        );
    }

    #[test]
    fn trailing_punctuation_trimmed() {
        assert_eq!(
            extract_url("visit https://example.com."),
            Some("https://example.com".to_string())
        );
    }

    #[test]
    fn no_url() {
        assert_eq!(extract_url("just some text"), None);
    }

    #[test]
    fn unicode_before_url() {
        assert_eq!(
            extract_url("café ☕ 日本語 https://example.com done"),
            Some("https://example.com".to_string())
        );
    }

    #[test]
    fn unicode_immediately_before_scheme() {
        assert_eq!(
            extract_url("→https://x.com"),
            Some("https://x.com".to_string())
        );
    }
}
