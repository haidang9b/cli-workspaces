//! Keys and mouse events as the bytes a terminal program expects (xterm
//! encoding), and the prefix key that starts a termdock command.

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEventKind};

/// The default prefix. Ctrl+A and Ctrl+B are taken by shells and Claude Code,
/// and VS Code's terminal grabs Ctrl+Q on Windows. Ctrl+] isn't a shortcut in
/// claude, gemini, codex or copilot that we know of. `[tui] prefix` changes it.
pub const DEFAULT_PREFIX: &str = "ctrl+]";

/// Bytes for a key press, or `None` for keys a terminal doesn't send.
/// `app_cursor` is the program's "application cursor keys" mode.
pub fn encode_key(key: &KeyEvent, app_cursor: bool) -> Option<Vec<u8>> {
    let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
    let alt = key.modifiers.contains(KeyModifiers::ALT);
    let shift = key.modifiers.contains(KeyModifiers::SHIFT);
    let modifier = 1 + u8::from(shift) + 2 * u8::from(alt) + 4 * u8::from(ctrl);
    let esc_if = |on: bool, rest: &[u8]| {
        let mut out = Vec::with_capacity(rest.len() + 1);
        if on {
            out.push(0x1b);
        }
        out.extend_from_slice(rest);
        out
    };

    let bytes = match key.code {
        KeyCode::Char(c) => {
            // Ctrl+Alt on a symbol is AltGr on many keyboard layouts: it types the symbol.
            if ctrl && alt && !c.is_ascii_alphabetic() {
                let mut buf = [0u8; 4];
                return Some(c.encode_utf8(&mut buf).as_bytes().to_vec());
            }
            if ctrl {
                esc_if(alt, &[ctrl_byte(c)?])
            } else {
                let mut buf = [0u8; 4];
                esc_if(alt, c.encode_utf8(&mut buf).as_bytes())
            }
        }
        // Shift+Enter / Ctrl+Enter send a line feed, which claude, gemini and
        // codex read as "new line" rather than "submit".
        KeyCode::Enter => esc_if(alt, if shift || ctrl { b"\n" } else { b"\r" }),
        KeyCode::Tab => esc_if(alt, b"\t"),
        KeyCode::BackTab => b"\x1b[Z".to_vec(),
        KeyCode::Backspace => esc_if(alt, if ctrl { b"\x08" } else { b"\x7f" }),
        KeyCode::Esc => esc_if(alt, b"\x1b"),
        KeyCode::Up => cursor_key(b'A', modifier, app_cursor),
        KeyCode::Down => cursor_key(b'B', modifier, app_cursor),
        KeyCode::Right => cursor_key(b'C', modifier, app_cursor),
        KeyCode::Left => cursor_key(b'D', modifier, app_cursor),
        KeyCode::Home => cursor_key(b'H', modifier, app_cursor),
        KeyCode::End => cursor_key(b'F', modifier, app_cursor),
        KeyCode::Insert => tilde_key(2, modifier),
        KeyCode::Delete => tilde_key(3, modifier),
        KeyCode::PageUp => tilde_key(5, modifier),
        KeyCode::PageDown => tilde_key(6, modifier),
        KeyCode::F(n @ 1..=4) => {
            let letter = b'P' + (n - 1);
            if modifier > 1 {
                format!("\x1b[1;{modifier}{}", letter as char).into_bytes()
            } else {
                vec![0x1b, b'O', letter]
            }
        }
        KeyCode::F(n @ 5..=12) => {
            const CODES: [u8; 8] = [15, 17, 18, 19, 20, 21, 23, 24];
            tilde_key(CODES[usize::from(n - 5)], modifier)
        }
        _ => return None,
    };
    Some(bytes)
}

fn cursor_key(letter: u8, modifier: u8, app_cursor: bool) -> Vec<u8> {
    if modifier > 1 {
        format!("\x1b[1;{modifier}{}", letter as char).into_bytes()
    } else if app_cursor {
        vec![0x1b, b'O', letter]
    } else {
        vec![0x1b, b'[', letter]
    }
}

fn tilde_key(code: u8, modifier: u8) -> Vec<u8> {
    if modifier > 1 {
        format!("\x1b[{code};{modifier}~").into_bytes()
    } else {
        format!("\x1b[{code}~").into_bytes()
    }
}

/// The control code for Ctrl+`c`. Terminals on Unix report Ctrl+\ ] ^ _ as
/// Ctrl+4 5 6 7, so both spellings map to the same byte.
fn ctrl_byte(c: char) -> Option<u8> {
    Some(match c {
        'a'..='z' => c as u8 - b'a' + 1,
        'A'..='Z' => c as u8 - b'A' + 1,
        ' ' | '@' | '2' => 0x00,
        '[' | '3' => 0x1b,
        '\\' | '4' => 0x1c,
        ']' | '5' => 0x1d,
        '^' | '6' => 0x1e,
        '_' | '-' | '7' => 0x1f,
        '?' | '8' => 0x7f,
        _ => return None,
    })
}

/// The key that switches from "typing into the session" to "termdock command".
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Prefix {
    byte: u8,
    label: String,
}

impl Prefix {
    /// Parse `ctrl+<key>`: a letter, `space`, or one of `\ ] ^ _`.
    /// Keys that programs need (Ctrl+C, Enter, Tab, Backspace, Esc, Ctrl+D) are refused.
    pub fn parse(text: &str) -> Result<Self, String> {
        let lower = text.trim().to_ascii_lowercase();
        let key = lower
            .strip_prefix("ctrl+")
            .or_else(|| lower.strip_prefix("ctrl-"))
            .or_else(|| lower.strip_prefix("c-"))
            .ok_or_else(|| format!("prefix {text:?} must look like \"ctrl+]\" or \"ctrl+q\""))?;
        let (byte, shown) = match key {
            "space" => (0x00, "Space".to_owned()),
            k if k.chars().count() == 1 => {
                let c = k.chars().next().unwrap_or(' ');
                if !(c.is_ascii_lowercase() || "\\]^_".contains(c)) {
                    return Err(format!(
                        "prefix {text:?}: use a letter, space, or one of \\ ] ^ _"
                    ));
                }
                (
                    ctrl_byte(c).unwrap_or(0),
                    c.to_ascii_uppercase().to_string(),
                )
            }
            _ => {
                return Err(format!(
                    "prefix {text:?}: use a letter, space, or one of \\ ] ^ _"
                ));
            }
        };
        const RESERVED: [(u8, &str); 6] = [
            (0x03, "Ctrl+C interrupts programs"),
            (0x04, "Ctrl+D ends input in shells"),
            (0x08, "Ctrl+H is Backspace"),
            (0x09, "Ctrl+I is Tab"),
            (0x0a, "Ctrl+J is a new line"),
            (0x0d, "Ctrl+M is Enter"),
        ];
        if let Some((_, why)) = RESERVED.iter().find(|(b, _)| *b == byte) {
            return Err(format!("prefix {text:?} isn't allowed: {why}"));
        }
        Ok(Self {
            byte,
            label: format!("Ctrl+{shown}"),
        })
    }

    pub fn matches(&self, key: &KeyEvent) -> bool {
        !key.modifiers.contains(KeyModifiers::ALT)
            && encode_key(key, false).is_some_and(|bytes| bytes == [self.byte])
    }

    /// The byte to send when the user presses the prefix twice.
    pub fn byte(&self) -> u8 {
        self.byte
    }

    /// "Ctrl+]"
    pub fn label(&self) -> &str {
        &self.label
    }
}

impl Default for Prefix {
    fn default() -> Self {
        // DEFAULT_PREFIX is a valid prefix; the tests check it.
        Self::parse(DEFAULT_PREFIX).unwrap_or(Self {
            byte: 0x1d,
            label: "Ctrl+]".into(),
        })
    }
}

/// Bytes for a mouse event at (`col`, `row`) inside the session, in the
/// program's chosen mouse mode, or `None` if the program doesn't want it.
pub fn encode_mouse(
    kind: MouseEventKind,
    modifiers: KeyModifiers,
    col: u16,
    row: u16,
    mode: vt100::MouseProtocolMode,
    encoding: vt100::MouseProtocolEncoding,
) -> Option<Vec<u8>> {
    use vt100::MouseProtocolMode as Mode;
    let button = |b: MouseButton| match b {
        MouseButton::Left => 0u16,
        MouseButton::Middle => 1,
        MouseButton::Right => 2,
    };
    let (code, release) = match (kind, mode) {
        (_, Mode::None) => return None,
        (MouseEventKind::Down(b), _) => (button(b), false),
        (MouseEventKind::Up(b), Mode::PressRelease | Mode::ButtonMotion | Mode::AnyMotion) => {
            (button(b), true)
        }
        (MouseEventKind::Drag(b), Mode::ButtonMotion | Mode::AnyMotion) => (button(b) + 32, false),
        (MouseEventKind::Moved, Mode::AnyMotion) => (3 + 32, false),
        (MouseEventKind::ScrollUp, _) => (64, false),
        (MouseEventKind::ScrollDown, _) => (65, false),
        (MouseEventKind::ScrollLeft, _) => (66, false),
        (MouseEventKind::ScrollRight, _) => (67, false),
        _ => return None,
    };
    let code = code
        + 4 * u16::from(modifiers.contains(KeyModifiers::SHIFT))
        + 8 * u16::from(modifiers.contains(KeyModifiers::ALT))
        + 16 * u16::from(modifiers.contains(KeyModifiers::CONTROL));
    let (x, y) = (u32::from(col) + 1, u32::from(row) + 1);

    match encoding {
        vt100::MouseProtocolEncoding::Sgr => {
            Some(format!("\x1b[<{code};{x};{y}{}", if release { 'm' } else { 'M' }).into_bytes())
        }
        legacy => {
            // Old encodings can't say which button was released.
            let code = if release { 3 | (code & !3) } else { code };
            let mut out = b"\x1b[M".to_vec();
            for value in [u32::from(code), x, y] {
                let value = value + 32;
                match legacy {
                    vt100::MouseProtocolEncoding::Utf8 => {
                        let c = char::from_u32(value)?;
                        let mut buf = [0u8; 4];
                        out.extend_from_slice(c.encode_utf8(&mut buf).as_bytes());
                    }
                    _ => out.push(u8::try_from(value).ok()?),
                }
            }
            Some(out)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crossterm::event::KeyEventKind;

    fn key(code: KeyCode, modifiers: KeyModifiers) -> KeyEvent {
        KeyEvent::new_with_kind(code, modifiers, KeyEventKind::Press)
    }

    fn enc(code: KeyCode, modifiers: KeyModifiers) -> Vec<u8> {
        encode_key(&key(code, modifiers), false).unwrap()
    }

    const NONE: KeyModifiers = KeyModifiers::NONE;
    const CTRL: KeyModifiers = KeyModifiers::CONTROL;
    const ALT: KeyModifiers = KeyModifiers::ALT;
    const SHIFT: KeyModifiers = KeyModifiers::SHIFT;

    #[test]
    fn text_and_control_keys() {
        assert_eq!(enc(KeyCode::Char('a'), NONE), b"a");
        assert_eq!(enc(KeyCode::Char('é'), NONE), "é".as_bytes());
        assert_eq!(enc(KeyCode::Char('c'), CTRL), [0x03]);
        assert_eq!(enc(KeyCode::Char('C'), CTRL | SHIFT), [0x03]);
        assert_eq!(enc(KeyCode::Char('x'), ALT), b"\x1bx");
        assert_eq!(enc(KeyCode::Char(' '), CTRL), [0x00]);
        assert_eq!(enc(KeyCode::Enter, NONE), b"\r");
        assert_eq!(enc(KeyCode::Enter, SHIFT), b"\n");
        assert_eq!(enc(KeyCode::Enter, ALT), b"\x1b\r");
        assert_eq!(enc(KeyCode::Backspace, NONE), [0x7f]);
        assert_eq!(enc(KeyCode::Esc, NONE), [0x1b]);
        assert_eq!(enc(KeyCode::BackTab, SHIFT), b"\x1b[Z");
    }

    #[test]
    fn altgr_symbols_type_the_symbol() {
        assert_eq!(enc(KeyCode::Char('@'), CTRL | ALT), b"@");
        assert_eq!(enc(KeyCode::Char('a'), CTRL | ALT), b"\x1b\x01");
    }

    #[test]
    fn cursor_and_function_keys() {
        assert_eq!(enc(KeyCode::Up, NONE), b"\x1b[A");
        assert_eq!(
            encode_key(&key(KeyCode::Up, NONE), true).unwrap(),
            b"\x1bOA"
        );
        assert_eq!(enc(KeyCode::Left, CTRL), b"\x1b[1;5D");
        assert_eq!(enc(KeyCode::Delete, NONE), b"\x1b[3~");
        assert_eq!(enc(KeyCode::PageUp, SHIFT), b"\x1b[5;2~");
        assert_eq!(enc(KeyCode::F(1), NONE), b"\x1bOP");
        assert_eq!(enc(KeyCode::F(5), NONE), b"\x1b[15~");
        assert_eq!(enc(KeyCode::F(12), CTRL), b"\x1b[24;5~");
        assert_eq!(encode_key(&key(KeyCode::CapsLock, NONE), false), None);
    }

    #[test]
    fn default_prefix_is_ctrl_bracket_in_both_spellings() {
        let prefix = Prefix::default();
        assert_eq!(prefix.label(), "Ctrl+]");
        assert_eq!(Prefix::parse(DEFAULT_PREFIX).unwrap(), prefix);
        // Windows reports Ctrl+]; Unix terminals report it as Ctrl+5.
        assert!(prefix.matches(&key(KeyCode::Char(']'), CTRL)));
        assert!(prefix.matches(&key(KeyCode::Char('5'), CTRL)));
        assert!(!prefix.matches(&key(KeyCode::Char(']'), NONE)));
        assert!(!prefix.matches(&key(KeyCode::Char(']'), CTRL | ALT)));
    }

    #[test]
    fn prefix_parsing() {
        assert_eq!(Prefix::parse("Ctrl+Q").unwrap().byte(), 0x11);
        assert_eq!(Prefix::parse("ctrl-a").unwrap().label(), "Ctrl+A");
        assert_eq!(Prefix::parse("ctrl+space").unwrap().byte(), 0);
        assert_eq!(Prefix::parse("ctrl+\\").unwrap().byte(), 0x1c);
        for bad in [
            "q", "alt+q", "ctrl+c", "ctrl+m", "ctrl+d", "ctrl+1", "ctrl+qq",
        ] {
            assert!(Prefix::parse(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn mouse_encodings() {
        use vt100::{MouseProtocolEncoding as E, MouseProtocolMode as M};
        let left = MouseEventKind::Down(MouseButton::Left);
        assert_eq!(encode_mouse(left, NONE, 0, 0, M::None, E::Sgr), None);
        assert_eq!(
            encode_mouse(left, NONE, 4, 2, M::PressRelease, E::Sgr).unwrap(),
            b"\x1b[<0;5;3M"
        );
        let up = MouseEventKind::Up(MouseButton::Left);
        assert_eq!(
            encode_mouse(up, NONE, 4, 2, M::PressRelease, E::Sgr).unwrap(),
            b"\x1b[<0;5;3m"
        );
        assert_eq!(encode_mouse(up, NONE, 4, 2, M::Press, E::Sgr), None);
        assert_eq!(
            encode_mouse(left, NONE, 0, 0, M::Press, E::Default).unwrap(),
            [0x1b, b'[', b'M', 32, 33, 33]
        );
        assert_eq!(
            encode_mouse(MouseEventKind::ScrollDown, CTRL, 0, 0, M::Press, E::Sgr).unwrap(),
            b"\x1b[<81;1;1M"
        );
        // Too far right for the 1-byte encoding.
        assert_eq!(encode_mouse(left, NONE, 300, 0, M::Press, E::Default), None);
    }
}
