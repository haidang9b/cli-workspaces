//! Colored output for the plain (non-TUI) commands, such as `ws list`.
//!
//! Color is used only when stdout is a terminal and `NO_COLOR` isn't set. On
//! Windows the console has to be told to understand ANSI color codes first.

use std::io::IsTerminal;
use std::sync::OnceLock;

use unicode_width::UnicodeWidthStr;

use crate::color::Rgb;

/// Whether to print colors. Decided once per run.
pub fn color_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        std::env::var_os("NO_COLOR").is_none() && std::io::stdout().is_terminal() && enable_ansi()
    })
}

/// `text` in `rgb` (24-bit color) when `on`, plain otherwise.
pub fn paint(text: &str, rgb: Option<Rgb>, on: bool) -> String {
    match rgb {
        Some(Rgb(r, g, b)) if on => format!("\x1b[38;2;{r};{g};{b}m{text}\x1b[0m"),
        _ => text.to_owned(),
    }
}

/// A block of color, for previews: `██`.
pub fn swatch(rgb: Rgb, on: bool) -> String {
    paint("██", Some(rgb), on)
}

/// `text` cut to `max` screen cells, ending in "…" if it was cut.
pub fn truncate(text: &str, max: usize) -> String {
    if text.width() <= max {
        return text.to_owned();
    }
    let mut out = String::new();
    for c in text.chars() {
        if out.width() + c.to_string().width() + 1 > max {
            break;
        }
        out.push(c);
    }
    if max > 0 {
        out.push('…');
    }
    out
}

/// `text` followed by spaces up to `target` screen cells. `width` is the
/// width of `text` as shown, which excludes any color codes in it.
pub fn pad(text: &str, width: usize, target: usize) -> String {
    format!("{text}{}", " ".repeat(target.saturating_sub(width)))
}

#[cfg(windows)]
fn enable_ansi() -> bool {
    use windows_sys::Win32::System::Console::{
        ENABLE_VIRTUAL_TERMINAL_PROCESSING, GetConsoleMode, GetStdHandle, STD_OUTPUT_HANDLE,
        SetConsoleMode,
    };
    // SAFETY: plain Win32 console calls on this process's own stdout handle;
    // `mode` is a valid, writable local for GetConsoleMode to fill in.
    unsafe {
        let handle = GetStdHandle(STD_OUTPUT_HANDLE);
        let mut mode = 0;
        if handle.is_null() || GetConsoleMode(handle, &mut mode) == 0 {
            return false;
        }
        mode & ENABLE_VIRTUAL_TERMINAL_PROCESSING != 0
            || SetConsoleMode(handle, mode | ENABLE_VIRTUAL_TERMINAL_PROCESSING) != 0
    }
}

#[cfg(not(windows))]
fn enable_ansi() -> bool {
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_is_cut_and_filled_up_by_screen_width() {
        assert_eq!(truncate("workspace", 5), "work…");
        assert_eq!(truncate("🚀🚀🚀", 4), "🚀…");
        assert_eq!(truncate("ok", 5), "ok");
        assert_eq!(pad("🚀", 2, 4), "🚀  ");
        assert_eq!(pad("too long", 8, 4), "too long");
    }

    #[test]
    fn paint_wraps_in_truecolor_codes_only_when_on() {
        let blue = Some(Rgb(0x3b, 0x82, 0xf6));
        assert_eq!(paint("★", blue, true), "\x1b[38;2;59;130;246m★\x1b[0m");
        assert_eq!(paint("★", blue, false), "★");
        assert_eq!(paint("★", None, true), "★");
    }
}
