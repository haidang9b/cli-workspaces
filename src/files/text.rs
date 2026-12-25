//! Reading a file as text and saving it, without ever writing over a change
//! someone else made meanwhile.

use std::fs::{self, Metadata};
use std::path::Path;
use std::time::UNIX_EPOCH;

use serde::Serialize;

use super::guard::Root;
use super::{Result, io, refuse};

/// Bigger files aren't opened as text.
const MAX_TEXT: u64 = 10 * 1024 * 1024;
/// A file with a NUL in its first bytes isn't text (git looks at as many).
const SNIFF: usize = 8000;
const BOM: &[u8] = b"\xef\xbb\xbf";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Content {
    Text,
    Binary,
    /// Over the limit; it may be text.
    Large,
}

/// The line endings of a text.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Eol {
    Lf,
    Crlf,
    Mixed,
    /// It has one line at most.
    None,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Document {
    /// Its full path.
    pub file: String,
    /// Another one whenever the file changes on disk.
    pub stamp: String,
    pub size: u64,
    pub kind: Content,
    /// Without the byte order mark. `None` unless `kind` is text.
    pub text: Option<String>,
    pub eol: Eol,
    pub bom: bool,
    /// Why it can't be saved.
    pub read_only: Option<String>,
}

/// What came of saving.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Saved {
    /// False: the file had changed, and nothing was written.
    pub saved: bool,
    /// The file's stamp now; `None` when it's gone.
    pub stamp: Option<String>,
}

fn stamp_of(meta: &Metadata) -> String {
    let time = meta
        .modified()
        .ok()
        .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |since| since.as_nanos());
    format!("{:x}-{time:x}", meta.len())
}

fn stamp_at(full: &Path) -> Option<String> {
    let meta = fs::metadata(full).ok()?;
    meta.is_file().then(|| stamp_of(&meta))
}

/// The file's stamp, or `None` when there's no such file (or none we may read).
pub fn stamp(root: &Root, path: &str) -> Option<String> {
    stamp_at(&root.readable(path).ok()?)
}

pub fn read(root: &Root, path: &str) -> Result<Document> {
    let full = root.readable(path)?;
    let meta = fs::metadata(&full).map_err(io(path))?;
    if !meta.is_file() {
        return refuse(format!("{path} isn't a file"));
    }
    let mut doc = Document {
        file: full.display().to_string(),
        stamp: stamp_of(&meta),
        size: meta.len(),
        kind: Content::Large,
        text: None,
        eol: Eol::None,
        bom: false,
        read_only: root.read_only(&full),
    };
    if meta.len() > MAX_TEXT {
        return Ok(doc);
    }
    let bytes = fs::read(&full).map_err(io(path))?;
    let Some(decoded) = decode(&bytes) else {
        doc.kind = Content::Binary;
        return Ok(doc);
    };
    if doc.read_only.is_none() && meta.permissions().readonly() {
        doc.read_only = Some("the file is marked read-only on disk".to_owned());
    }
    doc.kind = Content::Text;
    doc.eol = eol_of(&decoded.text);
    doc.bom = decoded.bom;
    doc.read_only = doc.read_only.or(decoded.problem);
    doc.text = Some(decoded.text);
    Ok(doc)
}

pub(super) struct Decoded {
    /// Without the byte order mark.
    pub text: String,
    pub bom: bool,
    /// Why writing the text back would change the file.
    pub problem: Option<String>,
}

/// The text in `bytes`, or `None` when they aren't text.
pub(super) fn decode(bytes: &[u8]) -> Option<Decoded> {
    let wide = match bytes {
        [0xff, 0xfe, rest @ ..] => Some((rest, u16::from_le_bytes as fn([u8; 2]) -> u16)),
        [0xfe, 0xff, rest @ ..] => Some((rest, u16::from_be_bytes as fn([u8; 2]) -> u16)),
        _ => None,
    };
    if let Some((rest, read)) = wide {
        let (pairs, _) = rest.as_chunks::<2>();
        let units: Vec<u16> = pairs.iter().map(|pair| read(*pair)).collect();
        return Some(Decoded {
            text: String::from_utf16_lossy(&units),
            bom: true,
            problem: Some("it's written in UTF-16, and only UTF-8 can be saved".to_owned()),
        });
    }
    if bytes[..bytes.len().min(SNIFF)].contains(&0) {
        return None;
    }
    let (bom, bytes) = match bytes.strip_prefix(BOM) {
        Some(rest) => (true, rest),
        None => (false, bytes),
    };
    let text = String::from_utf8_lossy(bytes);
    let problem = matches!(text, std::borrow::Cow::Owned(_))
        .then(|| "it isn't written in UTF-8, so some characters look wrong".to_owned());
    Some(Decoded {
        text: text.into_owned(),
        bom,
        problem,
    })
}

fn eol_of(text: &str) -> Eol {
    let crlf = text.matches("\r\n").count();
    let lf = text.matches('\n').count() - crlf;
    // An old Mac's line ending. Editors take it for one, so it counts.
    let cr = text.matches('\r').count() - crlf;
    match (crlf, lf, cr) {
        (0, 0, 0) => Eol::None,
        (0, _, 0) => Eol::Lf,
        (_, 0, 0) => Eol::Crlf,
        _ => Eol::Mixed,
    }
}

/// Write `text`, if the file is still the one with `expected`. `None` writes
/// whatever is there now: the user said so.
pub fn save(
    root: &Root,
    path: &str,
    text: &str,
    bom: bool,
    expected: Option<&str>,
) -> Result<Saved> {
    let full = root.writable(path)?;
    let mut bytes = Vec::with_capacity(text.len() + BOM.len());
    if bom {
        bytes.extend_from_slice(BOM);
    }
    bytes.extend_from_slice(text.as_bytes());
    write_if(&full, path, &bytes, expected)
}

/// Write `bytes` if the file still has the stamp `expected`. Written in place,
/// not through a new file, so links and permissions stay.
pub(super) fn write_if(
    full: &Path,
    path: &str,
    bytes: &[u8],
    expected: Option<&str>,
) -> Result<Saved> {
    if let Some(expected) = expected {
        let now = stamp_at(full);
        if now.as_deref() != Some(expected) {
            return Ok(Saved {
                saved: false,
                stamp: now,
            });
        }
    }
    fs::write(full, bytes).map_err(io(path))?;
    Ok(Saved {
        saved: true,
        stamp: stamp_at(full),
    })
}

#[cfg(test)]
mod tests {
    use super::super::testing::Dir;
    use super::*;

    #[test]
    fn reading_and_saving_keeps_every_byte() {
        let dir = Dir::new();
        for (name, bytes, eol, bom) in [
            ("lf.txt", &b"a\nb\n"[..], Eol::Lf, false),
            ("crlf.txt", b"a\r\nb\r\n", Eol::Crlf, false),
            ("open-end.txt", b"a\r\nb", Eol::Crlf, false),
            ("one.txt", "chào".as_bytes(), Eol::None, false),
            ("empty.txt", b"", Eol::None, false),
            ("bom.txt", b"\xef\xbb\xbfa\n", Eol::Lf, true),
            ("mixed.txt", b"a\r\nb\nc", Eol::Mixed, false),
            ("old-mac.txt", b"a\rb\n", Eol::Mixed, false),
        ] {
            dir.write(name, bytes);
            let root = dir.root();
            let doc = read(&root, name).unwrap();
            assert_eq!(
                (doc.kind, doc.eol, doc.bom),
                (Content::Text, eol, bom),
                "{name}"
            );
            assert_eq!(doc.read_only, None, "{name}");
            let text = doc.text.unwrap();
            assert!(!text.starts_with('\u{feff}'), "{name}");
            let saved = save(&root, name, &text, doc.bom, Some(&doc.stamp)).unwrap();
            assert!(saved.saved);
            assert_eq!(dir.bytes(name), bytes, "{name}");
        }
    }

    #[test]
    fn what_isnt_utf8_text_cant_be_saved() {
        let dir = Dir::new();
        dir.write("latin.txt", b"caf\xe9\n");
        dir.write("wide.txt", b"\xff\xfeh\0i\0");
        dir.write("pic.png", b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR");
        let root = dir.root();

        let latin = read(&root, "latin.txt").unwrap();
        assert_eq!(latin.kind, Content::Text);
        assert!(latin.text.unwrap().starts_with("caf"));
        assert!(latin.read_only.unwrap().contains("UTF-8"));

        let wide = read(&root, "wide.txt").unwrap();
        assert_eq!(wide.text.as_deref(), Some("hi"));
        assert!(wide.read_only.unwrap().contains("UTF-16"));

        let picture = read(&root, "pic.png").unwrap();
        assert_eq!((picture.kind, picture.text), (Content::Binary, None));
    }

    #[test]
    fn a_file_over_the_limit_isnt_read() {
        let dir = Dir::new();
        dir.write("big.log", "");
        let file = fs::File::options()
            .write(true)
            .open(dir.path("big.log"))
            .unwrap();
        file.set_len(MAX_TEXT + 1).unwrap();
        drop(file);
        let doc = read(&dir.root(), "big.log").unwrap();
        assert_eq!((doc.kind, doc.text), (Content::Large, None));
        assert_eq!(doc.size, MAX_TEXT + 1);
    }

    #[test]
    fn a_save_never_overwrites_a_change_it_didnt_see() {
        let dir = Dir::new();
        dir.write("a.txt", "one\n");
        let root = dir.root();
        let doc = read(&root, "a.txt").unwrap();
        dir.write("a.txt", "from the CLI\n");

        let refused = save(&root, "a.txt", "mine\n", false, Some(&doc.stamp)).unwrap();
        assert!(!refused.saved);
        assert_eq!(refused.stamp, stamp(&root, "a.txt"));
        assert_eq!(dir.bytes("a.txt"), b"from the CLI\n");

        // Overwrite is a choice of its own.
        assert!(save(&root, "a.txt", "mine\n", false, None).unwrap().saved);
        assert_eq!(dir.bytes("a.txt"), b"mine\n");
    }

    #[test]
    fn a_deleted_file_comes_back_only_when_asked() {
        let dir = Dir::new();
        dir.write("a.txt", "one\n");
        let root = dir.root();
        let doc = read(&root, "a.txt").unwrap();
        fs::remove_file(dir.path("a.txt")).unwrap();
        assert_eq!(stamp(&root, "a.txt"), None);

        let refused = save(&root, "a.txt", "mine\n", false, Some(&doc.stamp)).unwrap();
        assert_eq!((refused.saved, refused.stamp), (false, None));
        assert!(!dir.path("a.txt").exists());
        assert!(save(&root, "a.txt", "mine\n", false, None).unwrap().saved);
        assert_eq!(dir.bytes("a.txt"), b"mine\n");
    }

    #[test]
    fn a_clis_own_files_open_read_only() {
        let dir = Dir::new();
        let settings = dir.paths.home.join(".claude/settings.json");
        fs::create_dir_all(settings.parent().unwrap()).unwrap();
        fs::write(&settings, "{}").unwrap();
        let root = Root::open(&dir.paths.home, &dir.paths, &dir.config).unwrap();
        let doc = read(&root, ".claude/settings.json").unwrap();
        assert!(doc.read_only.unwrap().contains("Claude Code"));
        assert!(save(&root, ".claude/settings.json", "{1}", false, None).is_err());
        assert_eq!(fs::read(&settings).unwrap(), b"{}");
    }
}
