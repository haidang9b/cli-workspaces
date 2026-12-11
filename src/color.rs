//! Workspace colors: a few names, or any `#RRGGBB`.

/// Named colors and the hex value each one stands for.
pub const NAMED: &[(&str, Rgb)] = &[
    ("red", Rgb(0xef, 0x44, 0x44)),
    ("orange", Rgb(0xf9, 0x73, 0x16)),
    ("yellow", Rgb(0xea, 0xb3, 0x08)),
    ("green", Rgb(0x22, 0xc5, 0x5e)),
    ("teal", Rgb(0x14, 0xb8, 0xa6)),
    ("cyan", Rgb(0x06, 0xb6, 0xd4)),
    ("blue", Rgb(0x3b, 0x82, 0xf6)),
    ("purple", Rgb(0xa8, 0x55, 0xf7)),
    ("pink", Rgb(0xec, 0x48, 0x99)),
    ("gray", Rgb(0x6b, 0x72, 0x80)),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rgb(pub u8, pub u8, pub u8);

impl Rgb {
    /// `#rrggbb`, as Windows Terminal's `--tabColor` wants it.
    pub fn hex(self) -> String {
        format!("#{:02x}{:02x}{:02x}", self.0, self.1, self.2)
    }
}

/// Parse a color name (case-insensitive) or `#RRGGBB`.
pub fn parse(text: &str) -> Result<Rgb, String> {
    let text = text.trim();
    if let Some((_, rgb)) = NAMED
        .iter()
        .find(|(name, _)| name.eq_ignore_ascii_case(text))
    {
        return Ok(*rgb);
    }
    if let Some(hex) = text.strip_prefix('#')
        && hex.len() == 6
        && hex.chars().all(|c| c.is_ascii_hexdigit())
    {
        let channel = |i: usize| u8::from_str_radix(&hex[i..i + 2], 16);
        if let (Ok(r), Ok(g), Ok(b)) = (channel(0), channel(2), channel(4)) {
            return Ok(Rgb(r, g, b));
        }
    }
    Err(format!(
        "color {text:?} isn't a known name or #RRGGBB; names: {}",
        names()
    ))
}

pub fn names() -> String {
    NAMED
        .iter()
        .map(|(name, _)| *name)
        .collect::<Vec<_>>()
        .join(", ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_names_and_hex() {
        assert_eq!(parse("Blue"), Ok(Rgb(0x3b, 0x82, 0xf6)));
        assert_eq!(parse("#1E90FF"), Ok(Rgb(0x1e, 0x90, 0xff)));
        assert_eq!(parse(" green "), parse("green"));
    }

    #[test]
    fn rejects_junk() {
        for text in ["", "notacolor", "#12345", "#1234567", "#gggggg", "1e90ff"] {
            assert!(parse(text).is_err(), "{text:?} should be rejected");
        }
    }

    #[test]
    fn hex_round_trips() {
        for (_, rgb) in NAMED {
            assert_eq!(parse(&rgb.hex()), Ok(*rgb));
        }
    }
}
