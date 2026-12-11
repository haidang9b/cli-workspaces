//! Colored output for the plain (non-TUI) commands, such as `ws list`.
//!
//! Color is used only when stdout is a terminal and `NO_COLOR` isn't set. On
//! Windows the console has to be told to understand ANSI color codes first.

use std::io::IsTerminal;
use std::sync::OnceLock;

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
    fn paint_wraps_in_truecolor_codes_only_when_on() {
        let blue = Some(Rgb(0x3b, 0x82, 0xf6));
        assert_eq!(paint("★", blue, true), "\x1b[38;2;59;130;246m★\x1b[0m");
        assert_eq!(paint("★", blue, false), "★");
        assert_eq!(paint("★", None, true), "★");
    }
}
