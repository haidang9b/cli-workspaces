//! Web addresses in a program's output: where they are in a line, what the
//! user is shown of one, and handing one to their browser.
//!
//! The output is untrusted text: a program can print any address, and a name
//! can look like another one. So an address is shown and opened only as a URL
//! parser writes it, in plain ASCII, and what the user read is, letter by
//! letter, what opens. CLI Workspaces itself never goes there, and logs no
//! address: one can carry a login.

use std::net::Ipv6Addr;

use serde::Serialize;

pub type Result<T> = std::result::Result<T, WebError>;

const SCHEMES: [&str; 2] = ["https://", "http://"];

/// Windows takes no more, and a part of an address is another address.
const MAX_OPEN: usize = 2048;

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum WebError {
    #[error("only http and https addresses are opened")]
    NotWeb,
    #[error("that isn't an address a browser can open")]
    Malformed,
    #[error("it's too long to hand to the browser (over {MAX_OPEN} characters): copy it instead")]
    TooLong,
    #[error("the browser couldn't be opened: {0}")]
    NotOpened(String),
}

/// A part of a line that is a web address, in UTF-16 units.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct WebLink {
    pub start: usize,
    pub end: usize,
}

/// The web addresses in `text`, one line of a program's output.
pub fn links(text: &str) -> Vec<WebLink> {
    let units = |text: &str| text.encode_utf16().count();
    let mut links = Vec::new();
    let mut done = 0;
    for (mark, _) in text.match_indices("://") {
        let before = &text[..mark];
        let word = before.trim_end_matches(|c: char| c.is_ascii_alphanumeric());
        let start = word.len();
        let Some(scheme) = scheme_of(&text[start..]) else {
            continue;
        };
        if start < done {
            continue; // in another one, as in an archive's
        }
        let quote = word.chars().next_back().filter(|c| ['\'', '*'].contains(c));
        let address = address_in(&text[start..], quote);
        if address.len() > scheme {
            done = start + address.len();
            let start = units(&text[..start]);
            let end = start + units(address);
            links.push(WebLink { start, end });
        }
    }
    links
}

/// How long the scheme is that `text` starts with.
fn scheme_of(text: &str) -> Option<usize> {
    let starts = |scheme: &&str| {
        let start = text.get(..scheme.len());
        start.is_some_and(|start| start.eq_ignore_ascii_case(scheme))
    };
    SCHEMES.into_iter().find(starts).map(str::len)
}

/// The address that `text` starts with, without what belongs to the sentence
/// around it. `quote`: what stands right before it, if that also ends it.
fn address_in(text: &str, quote: Option<char>) -> &str {
    let mut open = Vec::new();
    let end = text.char_indices().find(|&(at, c)| match c {
        c if Some(c) == quote => true,
        '(' | '[' | '{' => {
            open.push(c);
            false
        }
        // One that was opened before the address ends it.
        ')' => open.pop() != Some('('),
        ']' => open.pop() != Some('['),
        '}' => open.pop() != Some('{'),
        // Two of them in a list without spaces.
        ',' | ';' => scheme_of(&text[at + 1..]).is_some(),
        c => !c.is_alphanumeric() && !"-._~:/?#@!$&'*+=%".contains(c),
    });
    let address = &text[..end.map_or(text.len(), |(at, _)| at)];
    address.trim_end_matches(['.', ',', ';', ':', '!', '?', '\'', '*'])
}

/// An address as it opens, and what the user should know about it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WebAddress {
    address: String,
    /// Where it leads: from and to where the host is in `address`.
    host: (usize, usize),
    /// A user name stands before the host. It can look like a host itself.
    signs_in: bool,
    /// The host with the letters it stands for, when it has others than a-z.
    letters: Option<String>,
}

impl WebAddress {
    /// `text`: an address as a URL parser writes it.
    pub fn new(text: &str) -> Result<Self> {
        let scheme = SCHEMES.iter().find(|scheme| text.starts_with(**scheme));
        let scheme = scheme.ok_or(WebError::NotWeb)?.len();
        let end = text[scheme..].find(['/', '?', '#']);
        let end = end.map_or(text.len(), |at| scheme + at);
        let start = text[..end].rfind('@').map_or(scheme, |at| at + 1);
        let host = host_of(&text[start..end]).ok_or(WebError::Malformed)?;

        let mut address = text[..end].to_owned();
        for c in text[end..].chars() {
            // A parser leaves these alone, but no address needs them, and they
            // mean something to a shell or in a command line.
            match c {
                '\\' | '^' | '`' | '{' | '|' | '}' => {
                    address.push_str(&format!("%{:02X}", u32::from(c)));
                }
                c => address.push(c),
            }
        }
        let fits = |c: u8| c.is_ascii_graphic() && !b"\"<>\\^`{|}".contains(&c);
        if !address.bytes().all(fits) {
            return Err(WebError::Malformed);
        }
        Ok(Self {
            address,
            host: (start, start + host.len()),
            signs_in: start > scheme,
            letters: letters(host)?,
        })
    }
}

/// The host in `text`, which may have a port after it.
fn host_of(text: &str) -> Option<&str> {
    let end = match text.starts_with('[') {
        true => text.find(']')? + 1,
        false => text.find(':').unwrap_or(text.len()),
    };
    let (host, port) = text.split_at(end);
    let port_fits = port.is_empty()
        || port.strip_prefix(':').is_some_and(|port| {
            port.bytes().all(|c| c.is_ascii_digit()) && port.parse::<u16>().is_ok()
        });
    let name = |c: u8| c.is_ascii_digit() || c.is_ascii_lowercase() || b"-._".contains(&c);
    let host_fits = match host.strip_prefix('[') {
        Some(inside) => inside.trim_end_matches(']').parse::<Ipv6Addr>().is_ok(),
        None => !host.is_empty() && host.bytes().all(name),
    };
    (port_fits && host_fits).then_some(host)
}

/// `host` as it reads, if some of it is written in punycode.
fn letters(host: &str) -> Result<Option<String>> {
    let names: Option<Vec<_>> = host
        .split('.')
        .map(|name| match name.strip_prefix("xn--") {
            Some(code) => punycode(code),
            None => Some(name.to_owned()),
        })
        .collect();
    let read = names.ok_or(WebError::Malformed)?.join(".");
    Ok((read != host).then_some(read))
}

/// The text that `code` stands for (RFC 3492).
fn punycode(code: &str) -> Option<String> {
    let (plain, code) = code.rsplit_once('-').unwrap_or(("", code));
    let mut text: Vec<char> = plain.chars().collect();
    let mut code = code.bytes();
    let (mut letter, mut at, mut bias) = (128_u32, 0_u32, 72_u32);
    while code.len() > 0 {
        let from = at;
        let (mut weight, mut step) = (1_u32, 36_u32);
        loop {
            let digit = match code.next()? {
                c @ b'a'..=b'z' => c - b'a',
                c @ b'0'..=b'9' => c - b'0' + 26,
                _ => return None,
            };
            let digit = u32::from(digit);
            at = at.checked_add(digit.checked_mul(weight)?)?;
            let least = step.saturating_sub(bias).clamp(1, 26);
            if digit < least {
                break;
            }
            weight = weight.checked_mul(36 - least)?;
            step += 36;
        }
        let length = u32::try_from(text.len()).ok()? + 1;
        let mut delta = (at - from) / if from == 0 { 700 } else { 2 };
        delta += delta / length;
        bias = 0;
        while delta > 455 {
            delta /= 35;
            bias += 36;
        }
        bias += 36 * delta / (delta + 38);
        letter = letter.checked_add(at / length)?;
        at %= length;
        text.insert(at as usize, char::from_u32(letter)?);
        at += 1;
    }
    Some(text.into_iter().collect())
}

/// Open `address`, the text of a `WebAddress`, in the user's browser. Only
/// because they picked that.
pub fn open(address: &str) -> Result<()> {
    open_with(address, browse)
}

fn open_with(
    address: &str,
    browse: impl FnOnce(&str) -> std::result::Result<(), String>,
) -> Result<()> {
    // Letter by letter what the user read, or nothing.
    if WebAddress::new(address)?.address != address {
        return Err(WebError::Malformed);
    }
    if address.len() > MAX_OPEN {
        return Err(WebError::TooLong);
    }
    browse(address).map_err(WebError::NotOpened)
}

/// Hand `address` to Windows, which starts the browser. No shell, and no
/// command line of ours.
#[cfg(windows)]
fn browse(address: &str) -> std::result::Result<(), String> {
    use std::ptr::{null, null_mut};
    use windows_sys::Win32::System::Com::{
        COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoInitializeEx, CoUninitialize,
    };
    use windows_sys::Win32::UI::Shell::ShellExecuteW;
    use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

    let wide = |text: &str| text.encode_utf16().chain([0]).collect::<Vec<u16>>();
    let (verb, address) = (wide("open"), wide(address));
    // SAFETY: both texts end in a NUL and outlive the call. COM is started for
    // this thread, as ShellExecuteW wants it, and ended if that worked.
    let code = unsafe {
        let com = CoInitializeEx(
            null(),
            (COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) as u32,
        );
        let code = ShellExecuteW(
            null_mut(),
            verb.as_ptr(),
            address.as_ptr(),
            null(),
            null(),
            SW_SHOWNORMAL,
        );
        if com >= 0 {
            CoUninitialize();
        }
        code as usize
    };
    // Up to 32 it's an error, by its documentation.
    if code > 32 {
        return Ok(());
    }
    Err(format!("Windows refused it (error {code})"))
}

#[cfg(not(windows))]
fn browse(address: &str) -> std::result::Result<(), String> {
    let program = if cfg!(target_os = "macos") {
        "/usr/bin/open"
    } else {
        "xdg-open"
    };
    // It can go on for as long as the browser does, so only starting it can fail.
    let mut command = std::process::Command::new(program);
    let started = command.arg(address).spawn();
    started.map(drop).map_err(|err| err.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(text: &str) -> Vec<String> {
        let units: Vec<u16> = text.encode_utf16().collect();
        links(text)
            .iter()
            .map(|link| String::from_utf16(&units[link.start..link.end]).unwrap())
            .collect()
    }

    #[test]
    fn an_address_is_found_in_what_stands_around_it() {
        for (text, expected) in [
            ("https://a.com", "https://a.com"),
            (
                "  ➜  Local:   http://localhost:5173/",
                "http://localhost:5173/",
            ),
            (
                "see https://a.com/x?y=1&z=%20#top now",
                "https://a.com/x?y=1&z=%20#top",
            ),
            ("Look at https://a.com/x.", "https://a.com/x"),
            ("Is it https://a.com/x?!", "https://a.com/x"),
            ("(https://a.com/x).", "https://a.com/x"),
            (
                "(https://a.com/Rust_(language))",
                "https://a.com/Rust_(language)",
            ),
            ("<https://a.com/x>", "https://a.com/x"),
            ("`https://a.com/x`", "https://a.com/x"),
            ("**https://a.com/x**", "https://a.com/x"),
            ("'https://a.com/it's", "https://a.com/it"),
            (r#"{"url":"https://a.com/x"}"#, "https://a.com/x"),
            (r"https://a.com/x\n", "https://a.com/x"),
            ("│https://a.com/x│", "https://a.com/x"),
            ("请访问https://a.com/x，然后", "https://a.com/x"),
            ("🚀 https://a.com/Hà_Nội…", "https://a.com/Hà_Nội"),
            ("git+https://a.com/x.git", "https://a.com/x.git"),
            ("HTTPS://A.com/x", "HTTPS://A.com/x"),
            (
                "https://web.archive.org/web/2020/https://a.com/",
                "https://web.archive.org/web/2020/https://a.com/",
            ),
        ] {
            assert_eq!(found(text), [expected], "{text}");
        }
        let two = ["http://localhost:1", "http://localhost:2/x"];
        for text in [
            "origins=http://localhost:1,http://localhost:2/x",
            "[http://localhost:1](http://localhost:2/x)",
            "['http://localhost:1','http://localhost:2/x']",
        ] {
            assert_eq!(found(text), two, "{text}");
        }
    }

    #[test]
    fn other_kinds_of_address_are_never_links() {
        for text in [
            "file:///c:/x.txt",
            "ms-settings:privacy",
            "ftp://a.com/x",
            "javascript://a.com/%0aalert(1)",
            "xhttps://a.com",
            "mailto:me@a.com",
            "//a.com/x",
            "www.a.com",
            "https:/a.com",
            "https://",
            "https:// a.com",
        ] {
            assert_eq!(found(text), [""; 0], "{text}");
        }
    }

    #[test]
    fn an_address_shows_where_it_leads() {
        for (text, host) in [
            ("https://a.com/x?y#z", "a.com"),
            ("http://localhost:5173/", "localhost"),
            ("http://127.0.0.1/", "127.0.0.1"),
            ("http://[::1]:3000/", "[::1]"),
            ("https://a.com@b.example/", "b.example"),
            ("https://a.com:443@b.example:8443/c@d", "b.example"),
            ("https://a.com/@b.example/", "a.com"),
            ("https://a.com?@b.example", "a.com"),
        ] {
            let address = WebAddress::new(text).unwrap();
            assert_eq!(address.address, text);
            assert_eq!(&text[address.host.0..address.host.1], host, "{text}");
        }
        let signs_in = |text| WebAddress::new(text).unwrap().signs_in;
        assert!(signs_in("https://a.com@b.example/"));
        assert!(signs_in("https://me:sesame@b.example/"));
        assert!(!signs_in("https://b.example/a@b"));
    }

    #[test]
    fn a_name_with_letters_that_look_like_others_shows_both_ways_to_write_it() {
        let letters = |text| WebAddress::new(text).unwrap().letters;
        for (text, expected) in [
            ("https://xn--bcher-kva.example/", "bücher.example"),
            ("https://xn--pple-43d.com/x", "\u{430}pple.com"),
            ("https://www.xn--mnchen-3ya.de/", "www.münchen.de"),
            ("https://xn--fsqu00a.xn--0zwm56d/", "例子.测试"),
        ] {
            assert_eq!(letters(text).as_deref(), Some(expected), "{text}");
        }
        assert_eq!(letters("https://apple.com/xn--pple-43d"), None);
        for text in ["https://xn--pple-4!d.com/", "https://xn--99999999.com/"] {
            assert_eq!(WebAddress::new(text), Err(WebError::Malformed), "{text}");
        }
    }

    /// Whether `address` was handed on, and what came of it. Nothing opens.
    fn opened(address: &str) -> (Option<String>, Result<()>) {
        let mut handed_on = None;
        let result = open_with(address, |address| {
            handed_on = Some(address.to_owned());
            Ok(())
        });
        (handed_on, result)
    }

    #[test]
    fn only_a_web_address_is_handed_to_the_browser() {
        // What means something to a shell is just a part of the address.
        for text in [
            "https://a.com/",
            "http://localhost:5173/x?a=1&calc.exe&b=%PATH%",
            "https://a.com/;calc'$(calc)%7Ccalc",
            "https://a.com/-x%20--y",
        ] {
            let (handed_on, result) = opened(text);
            assert_eq!(handed_on.as_deref(), Some(text));
            assert_eq!(result, Ok(()));
        }
        for text in [
            "",
            "file:///c:/none.exe",
            "ms-settings:privacy",
            "javascript:alert(1)",
            "none.exe",
            "--version",
            "-https://a.com/",
            r"\\server\share",
            " https://a.com/",
            "HTTPS://a.com/",
        ] {
            assert_eq!(opened(text), (None, Err(WebError::NotWeb)), "{text:?}");
        }
        for text in [
            "https://",
            "https:///x",
            "https://@/",
            "https://a b.com/",
            "https://a.com/x y",
            "https://a.com/\" --other",
            "https://a.com/\\\"",
            "https://a.com/x^y",
            "https://a.com/\r\ncalc",
            "https://a.com/\0",
            "https://a.com/\t",
            "https://a.com/<x>",
            "https://a.com/\u{202e}",
            "https://\u{430}pple.com/",
            "https://a\"b.com/",
            "https://a%20b.com/",
            "https://A.com/",
            "https://a.com:x/",
            "https://a.com:99999/",
            "https://a.com:+80/",
            "https://[::1/",
            "https://[a.com]/",
        ] {
            assert_eq!(opened(text), (None, Err(WebError::Malformed)), "{text:?}");
        }
    }

    #[test]
    fn an_address_too_long_to_hand_over_is_refused_not_cut() {
        let long = |length: usize| format!("{:x<length$}", "https://a.com/");
        assert_eq!(opened(&long(MAX_OPEN)).1, Ok(()));
        let longer = long(MAX_OPEN + 1);
        assert_eq!(opened(&longer), (None, Err(WebError::TooLong)));
        // It can still be read and copied.
        assert_eq!(WebAddress::new(&longer).unwrap().address, longer);
    }

    #[test]
    fn what_the_system_says_against_it_reaches_the_user() {
        let result = open_with("https://a.com/", |_| Err("no browser".to_owned()));
        assert!(result.unwrap_err().to_string().contains("no browser"));
    }
}
