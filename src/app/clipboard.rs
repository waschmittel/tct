//! Clipboard: the system clipboard (`arboard`), an in-process copy that
//! outlives it, and OSC 52 for terminals that reach the user's clipboard
//! when the system one is out of reach.

use std::sync::Mutex;

use arboard::Clipboard;

use super::App;

/// The last copied text, kept in-process: headless sessions (Docker, SSH,
/// ttyd) have no system clipboard, and paste must still work there.
static INTERNAL_CLIPBOARD: Mutex<Option<String>> = Mutex::new(None);

fn set_internal_clipboard(text: String) {
    if let Ok(mut lock) = INTERNAL_CLIPBOARD.lock() {
        *lock = Some(text);
    }
}

fn get_internal_clipboard() -> Option<String> {
    INTERNAL_CLIPBOARD.lock().ok().and_then(|lock| lock.clone())
}

/// Keep `text` in the internal clipboard and try the system one.
fn copy_native(text: &str) -> Result<(), String> {
    set_internal_clipboard(text.to_string());
    Clipboard::new()
        .and_then(|mut cb| cb.set_text(text))
        .map_err(|e| e.to_string())
}

/// Copy to the system clipboard where there is one; the internal clipboard
/// always gets it.
pub fn copy_to_system_clipboard(text: &str) {
    let _ = copy_native(text);
}

/// The system clipboard's text, or the internal clipboard's when the system
/// one is unavailable or empty.
pub fn get_from_system_clipboard() -> Option<String> {
    let system = Clipboard::new().ok().and_then(|mut cb| cb.get_text().ok());
    match system {
        Some(s) if !s.is_empty() => Some(s),
        _ => get_internal_clipboard(),
    }
}

impl App {
    /// `what` names the copied content in the status message, e.g.
    /// "title 'Fix login flow'" or "description of 'Fix login flow'".
    ///
    /// Tries the native system clipboard (`arboard`) first. When unavailable
    /// (e.g. inside a headless Docker container or remote SSH/ttyd session),
    /// falls back to emitting an OSC 52 terminal escape sequence so browser
    /// and remote terminals (`xterm.js`, iTerm2, kitty, WezTerm, Alacritty)
    /// can copy directly to the client clipboard.
    pub fn copy_to_clipboard(&mut self, text: String, what: &str) {
        let native_result = copy_native(&text);
        self.copy_to_clipboard_with(&text, what, native_result, &mut std::io::stdout().lock());
    }

    /// [`Self::copy_to_clipboard`] with the native result and the terminal
    /// stream injected, so tests can drive every fallback.
    pub(super) fn copy_to_clipboard_with(
        &mut self,
        text: &str,
        what: &str,
        native_result: Result<(), String>,
        osc52_out: &mut dyn std::io::Write,
    ) {
        let status = match native_result {
            Ok(()) => format!("Copied {what} to clipboard"),
            // No OSC 52 on the Linux console (the tier without `rich_glyphs`).
            Err(_) if self.caps.rich_glyphs && write_osc52_to(text, osc52_out).is_ok() => {
                format!("Copied {what} to clipboard using terminal")
            }
            Err(e) => format!("Clipboard not available: {e}"),
        };
        self.set_status(status);
    }
}

/// Format an OSC 52 clipboard escape sequence (`ESC ] 52 ; c ; <base64> BEL`).
pub(super) fn osc52_sequence(text: &str) -> String {
    let encoded = base64_encode(text.as_bytes());
    format!("\x1b]52;c;{encoded}\x07")
}

fn write_osc52_to(text: &str, out: &mut dyn std::io::Write) -> std::io::Result<()> {
    out.write_all(osc52_sequence(text).as_bytes())?;
    out.flush()
}

/// Standard RFC 4648 Base64 encoding (OSC 52 payloads, browser PDF export).
pub(crate) fn base64_encode(input: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let sextet = |n: u32, shift: u32| ALPHABET[((n >> shift) & 0x3f) as usize] as char;
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    for chunk in input.chunks(3) {
        let byte = |i: usize| chunk.get(i).copied().unwrap_or(0) as u32;
        let n = (byte(0) << 16) | (byte(1) << 8) | byte(2);
        out.push(sextet(n, 18));
        out.push(sextet(n, 12));
        out.push(if chunk.len() > 1 { sextet(n, 6) } else { '=' });
        out.push(if chunk.len() > 2 { sextet(n, 0) } else { '=' });
    }
    out
}
