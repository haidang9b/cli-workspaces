//! Which parts of a program's output name a file, to open it from there.
//!
//! The output is untrusted text: a program can print any path. So only a file
//! in the directory it was started in counts, one that Files would open too,
//! and a path that leads elsewhere is refused by its text, before the disk is
//! looked at. Nothing of it is logged.

use std::path::{MAIN_SEPARATOR, Path, is_separator};

use serde::Serialize;

use super::Root;
use crate::paths::strip_verbatim;

/// A part of a line that names a file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct OutputLink {
    /// Where it is in the line, in UTF-16 units.
    pub start: usize,
    pub end: usize,
    /// The file, as a path of the directory.
    pub path: String,
    pub line: Option<u32>,
    pub column: Option<u32>,
}

const QUOTES: [char; 3] = ['"', '\'', '`'];

/// What can stand right before or after a path in a line. Names can have most of
/// it too, so the longest part that is a file wins.
const AROUND: [char; 16] = [
    '"', '\'', '`', '(', ')', '[', ']', '{', '}', '<', '>', '|', ',', ';', ':', '=',
];

/// Longer lines aren't looked at (in bytes), and in others only so many parts:
/// a program can print anything.
const MAX_LINE: usize = 10_000;
const MAX_LOOKS: usize = 1_000;

/// The files that `text`, one line of a program's output, names. The program
/// was started in `started_in`, which is `root` as the user calls it.
pub fn output_links(root: &Root, started_in: &Path, text: &str) -> Vec<OutputLink> {
    let names = [root.dir(), started_in].map(|dir| dir.to_string_lossy().into_owned());
    let looks = MAX_LOOKS;
    let mut place = Directory { root, names, looks };
    let apart = |c: char| c.is_whitespace() || AROUND.contains(&c);
    let mut links = Vec::new();
    if text.len() > MAX_LINE {
        return links;
    }
    let mut at = 0;
    let mut before = None;
    while place.looks > 0
        && let Some(c) = text[at..].chars().next()
    {
        let rest = &text[at..];
        let starts = before.is_none_or(apart);
        if starts && place.leads_elsewhere(rest) {
            let end = |c: char| c.is_whitespace() || ['"', '`', '<', '>'].contains(&c);
            at += rest.find(end).unwrap_or(rest.len());
            before = None;
            continue;
        }
        let found = if starts { place.find(rest) } else { None };
        let Some((path, from, to)) = found else {
            before = Some(c);
            at += c.len_utf8();
            continue;
        };
        let (start, end) = (at + from, at + to);
        let spot = Spot::after(&text[end..]);
        at = end + spot.length;
        before = text[..at].chars().next_back();
        links.push(OutputLink {
            start: units(&text[..start]),
            end: units(&text[..at]),
            path,
            line: spot.line,
            column: spot.column,
        });
    }
    links
}

fn units(text: &str) -> usize {
    text.encode_utf16().count()
}

/// What the quotes that `text` starts with are around.
fn quoted(text: &str) -> Option<&str> {
    let quote = text.chars().next().filter(|c| QUOTES.contains(c))?;
    let inside = &text[1..];
    Some(&inside[..inside.find(quote)?])
}

/// The directory a program was started in.
struct Directory<'a> {
    root: &'a Root,
    /// Its full path. More than one, because a link can lead to it.
    names: [String; 2],
    /// How many more parts of the line are looked at.
    looks: usize,
}

impl Directory<'_> {
    /// The file that `text` starts with, and where in the text its path is.
    fn find(&mut self, text: &str) -> Option<(String, usize, usize)> {
        if let Some(inside) = quoted(text)
            && let Some((path, length)) = self.find_in(inside)
        {
            return Some((path, 1, 1 + length));
        }
        // Up to the next space, but the directory itself can have some.
        let own = self.after(text).map_or(0, |rest| text.len() - rest.len());
        let space = text[own..].find(char::is_whitespace);
        let (path, length) = self.find_in(&text[..space.map_or(text.len(), |at| own + at)])?;
        Some((path, 0, length))
    }

    /// The file that `text` starts with, and how much of the text its path is.
    fn find_in(&mut self, text: &str) -> Option<(String, usize)> {
        let mut part = text;
        while !part.is_empty() && self.looks > 0 {
            if let Some(path) = self.file(part) {
                return Some((path, part.len()));
            }
            let shorter = part.trim_end_matches(['.', '!', '?', '…']);
            part = match shorter.len() < part.len() {
                true => shorter,
                false => &part[..part.rfind(AROUND)?],
            };
        }
        None
    }

    /// The file that `text` is the path of.
    fn file(&mut self, text: &str) -> Option<String> {
        self.looks = self.looks.saturating_sub(1);
        let path = self.inside(text)?;
        // Most words name nothing, and this is a much quicker look.
        self.root.dir().join(&path).symlink_metadata().ok()?;
        let full = super::readable_file(self.root, &path).ok()?;
        // Under its real name, which is the one Files knows it by.
        let real = strip_verbatim(full.canonicalize().ok()?);
        let real = real.strip_prefix(self.root.dir()).ok()?;
        Some(real.to_str()?.replace(MAIN_SEPARATOR, "/"))
    }

    /// `text` as a path of the directory, going by the text alone: a look at
    /// `\\server\share` is already a message to that server.
    fn inside(&self, text: &str) -> Option<String> {
        if self.leads_elsewhere(text) {
            return None;
        }
        let mut names = Vec::new();
        for name in self.after(text).unwrap_or(text).split(is_separator) {
            match name {
                "" | "." => {}
                ".." => {
                    names.pop()?;
                }
                name if is_name(name) => names.push(name),
                _ => return None,
            }
        }
        (!names.is_empty()).then(|| names.join("/"))
    }

    /// Whether `text` starts with an address, a server, a drive or the top of
    /// one, and not with the directory's own full path.
    fn leads_elsewhere(&self, text: &str) -> bool {
        let scheme = |c: char| c.is_ascii_alphanumeric() || ['+', '-', '.'].contains(&c);
        let rest = text.trim_start_matches(scheme);
        let drive = cfg!(windows) && rest.starts_with(':') && text.len() - rest.len() == 1;
        (drive || rest.starts_with("://") || text.starts_with(is_separator))
            && self.after(text).is_none()
    }

    /// What comes after the directory's own full path, if `text` starts with it.
    fn after<'t>(&self, text: &'t str) -> Option<&'t str> {
        self.names.iter().find_map(|dir| {
            let mut rest = text;
            for part in dir.trim_end_matches(is_separator).split(is_separator) {
                rest = after_ignoring_case(rest, part)?;
                // `\\` in a text with escapes, such as JSON.
                let next = rest.trim_start_matches(is_separator);
                (next.len() < rest.len()).then_some(())?;
                rest = next;
            }
            Some(rest)
        })
    }
}

/// `text` without `start`. On Windows upper and lower case are the same.
fn after_ignoring_case<'t>(text: &'t str, start: &str) -> Option<&'t str> {
    let (own, rest) = text.split_at_checked(start.len())?;
    let same = own == start || (cfg!(windows) && own.to_lowercase() == start.to_lowercase());
    same.then_some(rest)
}

/// Whether a file can have this name. Windows makes something else of some: the
/// console of `con`, a hidden part of the file `a` of `a:b`, `a` of `a.`.
fn is_name(name: &str) -> bool {
    if cfg!(not(windows)) {
        return true;
    }
    let stem = name.split('.').next().unwrap_or(name).trim_end();
    let stem = stem.to_uppercase();
    let port = |kind| {
        stem.strip_prefix(kind)
            .map(|rest: &str| rest.chars().count())
    };
    let device = [port("COM"), port("LPT")].contains(&Some(1))
        || ["CON", "PRN", "AUX", "NUL", "CONIN$", "CONOUT$"].contains(&stem.as_str());
    let forbidden = |c: char| c.is_control() || ['<', '>', ':', '"', '|', '?', '*'].contains(&c);
    !device && !name.contains(forbidden) && !name.ends_with(['.', ' '])
}

/// Where in a file, as written right after its path.
#[derive(Default)]
struct Spot {
    line: Option<u32>,
    column: Option<u32>,
    /// How much of the text that is.
    length: usize,
}

impl Spot {
    /// `:12`, `:12:5`, `(12,5)` or `", line 12`.
    fn after(text: &str) -> Self {
        let rest = text.strip_prefix(QUOTES).unwrap_or(text);
        let found = None
            .or_else(|| numbers(rest.strip_prefix(':')?, ':'))
            .or_else(|| numbers(rest.strip_prefix(", line ")?, ':'))
            .or_else(|| {
                let (line, column, rest) = numbers(rest.strip_prefix('(')?, ',')?;
                Some((line, column, rest.strip_prefix(')')?))
            });
        let Some((line, column, rest)) = found else {
            return Self::default();
        };
        Self {
            line: Some(line).filter(|line| *line > 0),
            column: column.filter(|column| *column > 0),
            length: text.len() - rest.len(),
        }
    }
}

/// The number `text` starts with, one more if `between` comes next, and what follows.
fn numbers(text: &str, between: char) -> Option<(u32, Option<u32>, &str)> {
    let (first, rest) = number(text)?;
    match rest.strip_prefix(between).and_then(number) {
        Some((second, rest)) => Some((first, Some(second), rest)),
        None => Some((first, None, rest)),
    }
}

/// The number `text` starts with, and what follows. `2nd` isn't one.
fn number(text: &str) -> Option<(u32, &str)> {
    let end = text.find(|c: char| !c.is_ascii_digit());
    let (digits, rest) = text.split_at(end.unwrap_or(text.len()));
    let whole = !rest.starts_with(char::is_alphanumeric);
    whole.then_some((digits.parse().ok()?, rest))
}

#[cfg(test)]
mod tests {
    use super::super::testing::{Dir, link_dir};
    use super::*;

    /// What is a link in `text`, each as "the part of the line -> file line column".
    fn links(dir: &Dir, text: &str) -> Vec<String> {
        links_from(dir, &dir.path(""), text)
    }

    /// The same for a program started in `started_in`.
    fn links_from(dir: &Dir, started_in: &Path, text: &str) -> Vec<String> {
        let root = Root::open(started_in, &dir.paths, &dir.config).unwrap();
        let units: Vec<u16> = text.encode_utf16().collect();
        output_links(&root, started_in, text)
            .iter()
            .map(|link| {
                let part = String::from_utf16(&units[link.start..link.end]).unwrap();
                let numbers = [link.line, link.column].into_iter().flatten();
                let numbers: String = numbers.map(|number| format!(" {number}")).collect();
                format!("{part} -> {}{numbers}", link.path)
            })
            .collect()
    }

    /// A directory with these files in it.
    fn with(files: &[&str]) -> Dir {
        let dir = Dir::new();
        for file in files {
            dir.write(file, "x\n");
        }
        dir
    }

    #[test]
    fn a_path_is_a_link_with_its_line_and_column() {
        let dir = with(&["src/pty/mod.rs", "src/index.ts", "tools/a.py", "README.md"]);
        for (text, expected) in [
            ("see README.md", "README.md -> README.md"),
            (
                "src/pty/mod.rs:321: todo",
                "src/pty/mod.rs:321 -> src/pty/mod.rs 321",
            ),
            (
                "  --> src/pty/mod.rs:321:9",
                "src/pty/mod.rs:321:9 -> src/pty/mod.rs 321 9",
            ),
            (
                r#"  File "tools/a.py", line 12, in <module>"#,
                r#"tools/a.py", line 12 -> tools/a.py 12"#,
            ),
            (
                "src/index.ts(12,5): error TS2304: Cannot find name 'x'.",
                "src/index.ts(12,5) -> src/index.ts 12 5",
            ),
            (
                "src/index.ts(12): error",
                "src/index.ts(12) -> src/index.ts 12",
            ),
        ] {
            assert_eq!(links(&dir, text), [expected], "{text}");
        }
    }

    #[test]
    fn a_path_is_found_in_what_stands_around_it() {
        let dir = with(&[
            "src/a.rs",
            "src/b.rs",
            "app/(auth)/page.tsx",
            "app/[id]/page.tsx",
            "đường dẫn/tệp.md",
        ]);
        for (text, expected) in [
            ("● Update(src/a.rs)", "src/a.rs -> src/a.rs"),
            (
                "at main (src/a.rs:10:15)",
                "src/a.rs:10:15 -> src/a.rs 10 15",
            ),
            ("panicked at src/a.rs:3:5:", "src/a.rs:3:5 -> src/a.rs 3 5"),
            ("Look at `src/a.rs`.", "src/a.rs -> src/a.rs"),
            ("It's in src/a.rs.", "src/a.rs -> src/a.rs"),
            ("Is it src/a.rs?!", "src/a.rs -> src/a.rs"),
            ("In src/a.rs…", "src/a.rs -> src/a.rs"),
            ("see src/a.rs:12-20", "src/a.rs:12 -> src/a.rs 12"),
            ("src/a.rs:3:in 'main'", "src/a.rs:3 -> src/a.rs 3"),
            ("src/a.rs::tests::one", "src/a.rs -> src/a.rs"),
            ("src/a.rs(12 lines)", "src/a.rs -> src/a.rs"),
            ("src/a.rs:2nd", "src/a.rs -> src/a.rs"),
            ("src/a.rs:0", "src/a.rs:0 -> src/a.rs"),
            ("src/a.rs:99999999999", "src/a.rs -> src/a.rs"),
            ("--config=src/a.rs", "src/a.rs -> src/a.rs"),
            ("error:src/a.rs:7", "src/a.rs:7 -> src/a.rs 7"),
            (
                "app/(auth)/page.tsx(3,1)",
                "app/(auth)/page.tsx(3,1) -> app/(auth)/page.tsx 3 1",
            ),
            (
                "app/[id]/page.tsx:3",
                "app/[id]/page.tsx:3 -> app/[id]/page.tsx 3",
            ),
            (
                "🚀 \u{1f468}\u{200d}\u{1f4bb} src/a.rs",
                "src/a.rs -> src/a.rs",
            ),
            (
                "\"đường dẫn/tệp.md\":4",
                "đường dẫn/tệp.md\":4 -> đường dẫn/tệp.md 4",
            ),
        ] {
            assert_eq!(links(&dir, text), [expected], "{text}");
        }
        assert_eq!(
            links(&dir, "src/a.rs:1,src/b.rs src/a.rs"),
            [
                "src/a.rs:1 -> src/a.rs 1",
                "src/b.rs -> src/b.rs",
                "src/a.rs -> src/a.rs"
            ]
        );
        // The rest of a longer name isn't one.
        for text in ["src/a.rs.bak", "src/a.rs-old", "my/src/a.rs", "xsrc/a.rs"] {
            assert_eq!(links(&dir, text), [""; 0], "{text}");
        }
    }

    #[test]
    fn a_path_with_spaces_is_a_link_in_quotes() {
        let dir = with(&["my src/a file.rs", "file.rs"]);
        for (text, expected) in [
            (
                r#"in "my src/a file.rs":12:5"#,
                r#"my src/a file.rs":12:5 -> my src/a file.rs 12 5"#,
            ),
            (
                r#"File "my src/a file.rs", line 3, in f"#,
                r#"my src/a file.rs", line 3 -> my src/a file.rs 3"#,
            ),
            (
                "open 'my src/a file.rs:7' now",
                "my src/a file.rs:7 -> my src/a file.rs 7",
            ),
            ("`my src/a file.rs`", "my src/a file.rs -> my src/a file.rs"),
            // Not one name: what is a file in it still is.
            ("don't use file.rs, it's old", "file.rs -> file.rs"),
            (r#""read file.rs""#, "file.rs -> file.rs"),
        ] {
            assert_eq!(links(&dir, text), [expected], "{text}");
        }
    }

    #[test]
    fn a_path_can_be_written_in_other_ways() {
        let dir = with(&["src/a.rs", "b.rs"]);
        for text in ["./src/a.rs", "src//a.rs", "src/./a.rs", "src/x/../a.rs"] {
            assert_eq!(links(&dir, text), [format!("{text} -> src/a.rs")]);
        }
        if cfg!(windows) {
            for text in [r"src\a.rs", r".\src\a.rs", r"src\\a.rs", r"src\x/..\a.rs"] {
                assert_eq!(links(&dir, text), [format!("{text} -> src/a.rs")]);
            }
            // Files knows it by its real name.
            assert_eq!(links(&dir, "SRC/A.rs:3"), ["SRC/A.rs:3 -> src/a.rs 3"]);
        }
    }

    #[test]
    fn a_full_path_in_the_directory_is_a_link() {
        let dir = with(&["my project/src/a.rs", "my projects/src/a.rs"]);
        let started_in = dir.path("my project");
        let other = dir.temp.path().join("other name");
        let mut names = vec![started_in.clone()];
        if link_dir(&started_in, &other) {
            names.push(other.clone());
        }
        for name in &names {
            // A shell doesn't put quotes around it, whatever is in it.
            let full = name.join("src").join("a.rs").display().to_string();
            let mut ways = vec![full.clone()];
            if cfg!(windows) {
                ways.push(full.replace('\\', "/"));
                ways.push(full.replace('\\', r"\\"));
                ways.push(full.to_uppercase());
            }
            for full in ways {
                for (before, after) in [("", ""), ("at f (", ")"), ("File \"", "\", in f")] {
                    let text = format!("{before}{full}{after}");
                    let expected = [format!("{full} -> src/a.rs")];
                    assert_eq!(links_from(&dir, name, &text), expected, "{text}");
                }
            }
        }
        let next = dir.path("my projects").join("src").join("a.rs");
        let next = next.display().to_string();
        assert_eq!(links_from(&dir, &started_in, &next), [""; 0], "{next}");
    }

    #[test]
    fn only_a_file_in_the_directory_is_a_link() {
        let dir = with(&["src/a.rs", "etc/a.rs"]);
        std::fs::write(dir.temp.path().join("outside.rs"), "x").unwrap();
        let outside = dir.temp.path().join("elsewhere");
        std::fs::create_dir(&outside).unwrap();
        std::fs::write(outside.join("a.rs"), "x").unwrap();
        link_dir(&outside, &dir.path("link"));
        let full = dir.path("src/a.rs").display().to_string();
        let mut texts = vec![
            "src/missing.rs:3".to_owned(),
            "src".to_owned(),
            "src/".to_owned(),
            ".".to_owned(),
            "../outside.rs".to_owned(),
            "../src/a.rs".to_owned(), // not the one in here
            "src/../../outside.rs".to_owned(),
            "src/../../work/src/a.rs".to_owned(),
            dir.temp.path().join("outside.rs").display().to_string(),
            "link/a.rs".to_owned(),
            "/etc/a.rs".to_owned(),
            "//etc/a.rs".to_owned(),
            // Web addresses, and others.
            "https://example.com/src/a.rs".to_owned(),
            "(https://example.com?of=src/a.rs)".to_owned(),
            "url=https://example.com/?of=src/a.rs:3".to_owned(),
            "vscode://file/src/a.rs:3".to_owned(),
            format!("file:///{full}"),
            format!("file://{full}"),
            "// nothing".to_owned(),
            ":::((".to_owned(),
            String::new(),
        ];
        if cfg!(windows) {
            texts.extend([
                r"\\etc\a.rs".to_owned(),
                r"\etc\a.rs".to_owned(),
                r"C:src\a.rs".to_owned(),
                "C:src/a.rs:3".to_owned(),
                format!(r"\\?\{full}"),
                format!(r"\\.\{full}"),
                "nul".to_owned(),
            ]);
        }
        for text in texts {
            assert_eq!(links(&dir, &text), [""; 0], "{text}");
        }
        // What comes after an address counts again.
        assert_eq!(
            links(&dir, "<https://example.com>src/a.rs, src/a.rs"),
            ["src/a.rs -> src/a.rs"; 2]
        );
    }

    /// Nothing on the outside shows whether a server was asked, so this looks at the step before the disk.
    #[test]
    fn what_leads_elsewhere_is_refused_by_its_text() {
        let dir = with(&[]);
        let root = dir.root();
        let names = [root.dir(), &dir.path("")].map(|dir| dir.display().to_string());
        let looks = 1;
        let place = Directory {
            root: &root,
            names,
            looks,
        };
        assert_eq!(place.inside("a/b.rs").as_deref(), Some("a/b.rs"));
        for text in [
            "/a",
            "//server/share/a",
            "https://server/a",
            "file://server/a",
            "..",
            "a/../..",
            "../a",
            "a/../../b",
        ] {
            assert_eq!(place.inside(text), None, "{text}");
        }
        if cfg!(windows) {
            for text in [
                r"\\server\share\a",
                r"\/server/share/a",
                r"/\server\share\a",
                r"\\?\UNC\server\share\a",
                r"\\.\pipe\a",
                r"\a",
                r"C:\a",
                "C:a",
                "a/C:/b",
                "a:hidden",
                "con",
                "a/NUL",
                "a/nul.txt/b",
                "Aux .rs",
                "com1",
                "lpt9.txt",
                "COM²",
                "a.rs.",
                "a.rs ",
                "a?.rs",
            ] {
                assert_eq!(place.inside(text), None, "{text}");
            }
            for name in ["console.rs", "com.rs", "com10", "nul-1", "comma"] {
                assert_eq!(place.inside(name).as_deref(), Some(name));
            }
        }
        // The top of a drive ends in a separator of its own.
        let top = if cfg!(windows) { r"Q:\" } else { "/" };
        let names = [top, top].map(str::to_owned);
        let place = Directory {
            root: &root,
            names,
            looks,
        };
        assert_eq!(place.inside(&format!("{top}a.rs")).as_deref(), Some("a.rs"));
    }

    #[test]
    fn a_login_is_never_a_link() {
        let dir = Dir::new();
        dir.in_home(&[
            ".codex/auth.json",
            ".codex/config.toml",
            ".claude/.credentials.json",
            "code/auth.json",
        ]);
        let text = ".codex/auth.json:1 .claude/.credentials.json .codex/config.toml code/auth.json";
        assert_eq!(
            links_from(&dir, &dir.paths.home, text),
            [
                ".codex/config.toml -> .codex/config.toml",
                "code/auth.json -> code/auth.json"
            ]
        );
    }

    #[test]
    fn only_so_much_of_a_line_is_looked_at() {
        let dir = with(&["src/a.rs"]);
        let words = "x ".repeat(200);
        assert_eq!(links(&dir, &format!("{words}src/a.rs")).len(), 1);
        for before in ["x ".repeat(1500), "(".repeat(3000), "=".repeat(100_000)] {
            assert_eq!(links(&dir, &format!("{before} src/a.rs")), [""; 0]);
        }
        let long = "x".repeat(100_000);
        assert_eq!(links(&dir, &format!("src/a.rs {long}")), [""; 0]);
    }
}
