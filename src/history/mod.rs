//! Saved sessions: the conversations the tools saved to disk, listed in one
//! place. Read-only, and only what is needed to recognize one: its title or
//! first prompt, its directory, and when it was last used.
//!
//! How a tool saves them is its adapter's business. What all of them share is
//! here: what a saved session is called, order, filters, and the command.

mod ends;
mod page;
mod places;
mod resume;

use std::fmt::Write as _;
use std::io;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;

use anyhow::{Result, bail};
use serde::Serialize;
use unicode_normalization::UnicodeNormalization;
use unicode_normalization::char::is_combining_mark;
use unicode_width::UnicodeWidthStr;

use crate::adapters::{self, ToolId};
use crate::config::Config;
use crate::paths::{Paths, comparable, comparable_as_is};
use crate::state::{ago, now};
use crate::term::{pad, truncate};
use places::places;

pub use ends::Ends;
pub use page::{Item, Page, page};
pub use places::Start;
pub use resume::{Resumable, check, cmd as resume_cmd, find, matching, may_be_running_question};

/// How many files are read at once.
const READERS: usize = 16;
/// For how many seconds after a change a program may still have it open.
const MAY_BE_RUNNING: u64 = 60;

/// One conversation a tool saved, as its adapter found it.
#[derive(Debug, Clone, PartialEq)]
pub struct SavedSession {
    pub tool: ToolId,
    pub id: String,
    /// The title the tool gave it, or the user in the tool.
    pub name: Option<String>,
    /// The first thing the user typed.
    pub prompt: Option<String>,
    /// Where it belongs, when the tool's file says so.
    pub dir: Option<PathBuf>,
    /// When it was last used, in seconds since the Unix epoch.
    pub used: u64,
    /// When its file last changed: later than `used` when the tool wrote
    /// something else to it, such as its state on exit.
    pub changed: u64,
    /// The ways to start the tool that find it again. [`list`] fills them in:
    /// they depend on the config dir, which means nothing to an adapter.
    pub starts: Vec<Start>,
}

impl SavedSession {
    /// What to call it: its title, else the first line of the first prompt, else its id.
    pub fn title(&self) -> String {
        [&self.name, &self.prompt]
            .into_iter()
            .flatten()
            .map(|text| first_line(text))
            .find(|line| !line.is_empty())
            .unwrap_or_else(|| without_codes(&self.id))
    }

    /// What it's marked with: the ways to start its tool that find it again,
    /// such as `claude` or `claude:work`.
    pub fn label(&self) -> String {
        if self.starts.is_empty() {
            return self.tool.to_string();
        }
        let labels: Vec<String> = self.starts.iter().map(|s| s.label(self.tool)).collect();
        labels.join(", ")
    }

    /// The profiles whose config dir it's in, by name.
    pub fn profiles(&self) -> impl Iterator<Item = &str> {
        let profiles = self
            .starts
            .iter()
            .filter_map(|start| start.profile.as_ref());
        profiles.map(|(name, _)| name.as_str())
    }

    /// Whether some program may still have it open. A guess: it changed only
    /// just now. Two at once would write to the same file.
    pub fn may_be_running(&self, now: u64) -> bool {
        now.saturating_sub(self.changed) < MAY_BE_RUNNING
    }
}

/// The first line that says something, with single spaces.
fn first_line(text: &str) -> String {
    text.lines()
        .map(|line| {
            let words = line.split_whitespace().map(without_codes);
            let words: Vec<String> = words.filter(|word| !word.is_empty()).collect();
            words.join(" ")
        })
        .find(|line| !line.is_empty())
        .unwrap_or_default()
}

/// Safe to print: a tool's file can hold anything, and so can its name.
/// Escape codes in them must not reach the terminal.
pub(crate) fn without_codes(text: &str) -> String {
    text.chars().filter(|c| !c.is_control()).collect()
}

/// The saved sessions of every tool, or of `tool`, the most recently used
/// first: those in the tools' usual places and in the config dirs of profiles.
/// Without a config that can be read, only the former.
pub fn list(paths: &Paths, tool: Option<ToolId>) -> Vec<SavedSession> {
    let config = Config::load(&paths.config_file()).unwrap_or_else(|_| {
        // Not why: the message quotes the config.
        tracing::warn!("the config can't be read: leaving out the saved sessions of profiles");
        Config::default()
    });
    list_with(paths, &config, tool)
}

/// The same with a config that was read already.
pub fn list_with(paths: &Paths, config: &Config, tool: Option<ToolId>) -> Vec<SavedSession> {
    let mut all = Vec::new();
    for adapter in adapters::all() {
        if tool.is_some_and(|tool| tool != adapter.id()) {
            continue;
        }
        for place in places(paths, config, adapter.as_ref()) {
            let mut found = adapter.saved_sessions(&place.dir);
            for session in &mut found {
                session.starts.clone_from(&place.starts);
            }
            all.append(&mut found);
        }
    }
    all.sort_by(|a, b| b.used.cmp(&a.used).then_with(|| a.id.cmp(&b.id)));
    all
}

/// Read the files of saved sessions, several at once: on Windows a virus
/// scanner looks at each the first time it's opened, which takes far longer
/// than reading it. One that can't be read is left out, also when `read` has a
/// bug and panics on it. The log names it, and never says what's in it.
pub fn read_all(
    files: &[PathBuf],
    read: impl Fn(&Path) -> io::Result<Option<SavedSession>> + Sync,
) -> Vec<SavedSession> {
    let read = |file: &PathBuf| match catch_unwind(AssertUnwindSafe(|| read(file))) {
        Ok(Ok(session)) => session,
        Ok(Err(err)) => {
            tracing::debug!(file = %file.display(), %err, "skipping a saved session");
            None
        }
        Err(_) => {
            tracing::error!(file = %file.display(), "reading a saved session panicked");
            None
        }
    };
    let next = AtomicUsize::new(0);
    let work = || {
        std::iter::from_fn(|| files.get(next.fetch_add(1, Ordering::Relaxed)))
            .filter_map(read)
            .collect::<Vec<_>>()
    };
    let workers = files.len().min(READERS);
    thread::scope(|scope| {
        let running: Vec<_> = (0..workers).map(|_| scope.spawn(work)).collect();
        running
            .into_iter()
            .filter_map(|worker| worker.join().ok())
            .flatten()
            .collect()
    })
}

/// Which saved sessions to show.
#[derive(Debug, Default)]
pub struct Filter {
    /// Words that all have to be in its title, first prompt or directory, folded.
    words: Vec<String>,
    /// Only those of this directory, or of one inside it: as it was given, and
    /// resolved. A tool may have saved either.
    project: Option<[PathBuf; 2]>,
    tool: Option<ToolId>,
}

impl Filter {
    pub fn new(query: &str, project: Option<&Path>) -> Self {
        Self {
            words: query.split_whitespace().map(fold).collect(),
            project: project.map(|dir| [comparable_as_is(dir), comparable(dir)]),
            tool: None,
        }
    }

    /// Only those of `tool`, whatever its profile. `None`: of every one.
    pub fn of_tool(self, tool: Option<ToolId>) -> Self {
        Self { tool, ..self }
    }

    pub fn matches(&self, session: &SavedSession) -> bool {
        let dir = session.dir.as_deref();
        let in_project = self.project.as_ref().is_none_or(|project| {
            let dir = dir.map(comparable_as_is);
            dir.is_some_and(|dir| project.iter().any(|project| dir.starts_with(project)))
        });
        in_project
            && self.tool.is_none_or(|tool| tool == session.tool)
            && (self.words.is_empty() || {
                let text = fold(&format!(
                    "{}\n{}\n{}",
                    session.name.as_deref().unwrap_or_default(),
                    session.prompt.as_deref().unwrap_or_default(),
                    dir.unwrap_or(Path::new("")).display()
                ));
                self.words.iter().all(|word| text.contains(word))
            })
    }
}

/// Without case and accents, as the sidebar's search compares: "Đà Nẵng" is "da nang".
fn fold(text: &str) -> String {
    text.nfd()
        .filter(|c| !is_combining_mark(*c))
        .flat_map(char::to_lowercase)
        .map(|c| if c == 'đ' { 'd' } else { c })
        .collect()
}

/// What `cliws history` was asked for.
#[derive(Debug)]
pub struct Options {
    pub query: String,
    pub tool: Option<ToolId>,
    pub project: Option<PathBuf>,
    pub limit: usize,
    pub json: bool,
}

/// `cliws history`
pub fn cmd(paths: &Paths, options: &Options) -> Result<()> {
    if let Some(tool) = options.tool {
        let adapter = adapters::get(tool);
        if !adapter.lists_saved_sessions() {
            bail!(
                "CLI Workspaces can't list the saved sessions of {} yet",
                adapter.display_name()
            );
        }
    }
    let project = options.project.as_ref().map(|dir| paths.cwd.join(dir));
    let filter = Filter::new(&options.query, project.as_deref());
    let config = Config::load(&paths.config_file())?;
    let found: Vec<SavedSession> = list_with(paths, &config, options.tool)
        .into_iter()
        .filter(|session| filter.matches(session))
        .collect();
    let shown = &found[..found.len().min(options.limit)];
    if options.json {
        println!("{}", json(shown, found.len())?);
    } else {
        print!("{}", render(shown, found.len(), now()));
    }
    Ok(())
}

fn json(shown: &[SavedSession], total: usize) -> serde_json::Result<String> {
    let text = serde_json::to_string_pretty(&Listing {
        total,
        saved_sessions: shown.iter().map(Row::from).collect(),
    })?;
    // JSON only has to escape the first 32, but terminals act on these too.
    Ok(('\u{7f}'..='\u{9f}').fold(text, |text, code| {
        text.replace(code, &format!("\\u{:04x}", u32::from(code)))
    }))
}

/// `cliws history --json`
#[derive(Serialize)]
struct Listing<'a> {
    /// How many there are, shown or not.
    total: usize,
    saved_sessions: Vec<Row<'a>>,
}

#[derive(Serialize)]
struct Row<'a> {
    tool: ToolId,
    id: &'a str,
    title: String,
    dir: Option<&'a Path>,
    /// Seconds since the Unix epoch.
    used: u64,
    /// Those whose config dir it's in. None: only the usual place.
    profiles: Vec<&'a str>,
}

impl<'a> From<&'a SavedSession> for Row<'a> {
    fn from(session: &'a SavedSession) -> Self {
        Self {
            tool: session.tool,
            id: &session.id,
            title: session.title(),
            dir: session.dir.as_deref(),
            used: session.used,
            profiles: session.profiles().collect(),
        }
    }
}

/// Screen cells a title may take; longer ones end in "…".
const TITLE_MAX: usize = 60;
/// How much of an id is shown.
const ID_SHOWN: usize = 8;

/// A line for each, in columns, with the first `id_shown` characters of its id.
fn table<'a>(
    shown: impl IntoIterator<Item = &'a SavedSession>,
    id_shown: usize,
    now: u64,
) -> String {
    let rows: Vec<[String; 5]> = shown
        .into_iter()
        .map(|session| {
            let dir = session.dir.as_deref().unwrap_or(Path::new(""));
            [
                session.label(),
                without_codes(&session.id).chars().take(id_shown).collect(),
                ago(Some(session.used), now),
                truncate(&session.title(), TITLE_MAX),
                without_codes(&dir.to_string_lossy()),
            ]
        })
        .collect();
    let mut widths = [0; 5];
    for row in &rows {
        for (width, cell) in widths.iter_mut().zip(row) {
            *width = cell.width().max(*width);
        }
    }
    let mut out = String::new();
    for row in &rows {
        let cells: Vec<String> = row
            .iter()
            .zip(widths)
            .map(|(cell, width)| pad(cell, cell.width(), width))
            .collect();
        let _ = writeln!(out, "{}", cells.join("  ").trim_end());
    }
    out
}

fn render(shown: &[SavedSession], total: usize, now: u64) -> String {
    let mut out = table(shown, ID_SHOWN, now);
    let sessions = if total == 1 {
        "saved session"
    } else {
        "saved sessions"
    };
    let _ = match (shown.len(), total) {
        (_, 0) => writeln!(out, "No {sessions} found."),
        (all, total) if all == total => writeln!(out, "\n{total} {sessions}."),
        (some, total) => writeln!(
            out,
            "\n{some} of {total} {sessions}. See more with --limit."
        ),
    };
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Profile;

    fn session(id: &str, name: &str, prompt: &str, dir: &str) -> SavedSession {
        SavedSession {
            tool: ToolId::Claude,
            id: id.to_owned(),
            name: (!name.is_empty()).then(|| name.to_owned()),
            prompt: (!prompt.is_empty()).then(|| prompt.to_owned()),
            dir: Some(dir.into()),
            used: 0,
            changed: 0,
            starts: Vec::new(),
        }
    }

    #[test]
    fn the_most_recently_used_comes_first() {
        let tmp = tempfile::tempdir().unwrap();
        let paths = Paths::under(tmp.path());
        let project = paths.in_home(".claude/projects/-code-api");
        std::fs::create_dir_all(&project).unwrap();
        for (id, day) in [("middle", 2), ("newest", 3), ("oldest", 1)] {
            let line = format!(
                r#"{{"type":"user","message":{{"content":"hi"}},"timestamp":"2026-03-0{day}T10:00:00Z"}}"#
            );
            std::fs::write(project.join(format!("{id}.jsonl")), line).unwrap();
        }
        let ids: Vec<_> = list(&paths, None).into_iter().map(|s| s.id).collect();
        assert_eq!(ids, ["newest", "middle", "oldest"]);
        assert_eq!(list(&paths, Some(ToolId::Claude)).len(), 3);
        assert_eq!(list(&paths, Some(ToolId::Gemini)), []);
    }

    #[test]
    fn a_query_looks_in_the_title_the_first_prompt_and_the_directory() {
        let saved = session(
            "1",
            "Sửa trang Đà Nẵng",
            "the Login test fails",
            "/code/Shop",
        );
        let found = |query: &str| Filter::new(query, None).matches(&saved);
        for query in [
            "",
            "da nang",
            "ĐÀ nẵng",
            "login",
            "shop",
            "fails shop trang",
        ] {
            assert!(found(query), "{query:?} should find it");
        }
        for query in ["hue", "login hue", "da nang2"] {
            assert!(!found(query), "{query:?} shouldn't find it");
        }
    }

    #[test]
    fn a_project_is_a_directory_and_what_is_inside_it() {
        let shop = Filter::new("", Some(Path::new("/code/shop")));
        let within = |dir: &str| shop.matches(&session("1", "", "hi", dir));
        assert!(within("/code/shop"));
        assert!(within("/code/shop/tests"));
        assert!(!within("/code/shop-old"));
        assert!(!within("/code"));
        let nowhere = SavedSession {
            dir: None,
            ..session("1", "", "hi", "/")
        };
        assert!(!shop.matches(&nowhere));
    }

    #[test]
    fn a_filter_can_be_for_one_cli_with_whichever_profile() {
        let own = session("own", "", "hi", "/code/shop");
        let start = Start {
            profile: Some(("work".to_owned(), Profile::new(ToolId::Claude))),
            config_dir: Some("/claude-work".into()),
        };
        let at_work = SavedSession {
            starts: vec![start],
            ..session("at-work", "", "hi", "/code/shop")
        };
        let other = SavedSession {
            tool: ToolId::Gemini,
            ..session("other", "", "hi", "/code/shop")
        };
        let elsewhere = session("elsewhere", "", "hi", "/code/docs");
        let found = |tool: Option<ToolId>| -> Vec<&str> {
            let filter = Filter::new("hi", Some(Path::new("/code/shop"))).of_tool(tool);
            let all = [&own, &at_work, &other, &elsewhere];
            let found = all.into_iter().filter(|one| filter.matches(one));
            found.map(|one| one.id.as_str()).collect()
        };
        assert_eq!(found(Some(ToolId::Claude)), ["own", "at-work"]);
        assert_eq!(found(Some(ToolId::Gemini)), ["other"]);
        assert_eq!(found(None), ["own", "at-work", "other"]);
    }

    #[test]
    fn a_title_is_one_line_that_cannot_control_the_terminal() {
        let title = |text: &str| session("the-id", text, "", "/").title();
        assert_eq!(title("\n  \n Fix\tthe   test \nand more"), "Fix the test");
        assert_eq!(title("a\u{1b}[2J\u{7}b\u{9b}31m"), "a[2Jb31m");
        assert_eq!(title("\u{1b}\n"), "the-id");
        assert_eq!(session("a\u{1b}[2Jb", "", "", "/").title(), "a[2Jb");
    }

    #[test]
    fn a_row_has_the_cli_the_id_the_age_the_title_and_the_directory() {
        let mut one = session("7d1f0c52-aaaa", "Sửa trang", "", "/code/my  docs\u{1b}[2J");
        one.used = 100_000 - 60;
        let mut two = session("b\u{1b}03e9a14", "", &"long ".repeat(20), "/code");
        two.used = 100_000 - 3 * 3_600;
        let long = "long ".repeat(12);
        let expected = format!(
            "claude  7d1f0c52  1m ago  Sửa trang{}  /code/my  docs[2J\n\
             claude  b03e9a14  3h ago  {}…  /code\n\n2 of 9 saved sessions. See more with --limit.\n",
            " ".repeat(51),
            &long[..59],
        );
        assert_eq!(render(&[one, two], 9, 100_000), expected);
        assert_eq!(render(&[], 0, 0), "No saved sessions found.\n");
    }

    #[test]
    fn json_cannot_control_the_terminal_and_keeps_every_character() {
        let odd = session("i\u{9b}d", "a\u{1b}b", "", "/code/\u{7f}\u{9b}31m");
        let text = json(&[odd], 5).unwrap();
        assert!(
            !text.contains(|c: char| c.is_control() && c != '\n'),
            "{text:?}"
        );
        let read: serde_json::Value = serde_json::from_str(&text).unwrap();
        assert_eq!(read["total"], 5);
        let row = &read["saved_sessions"][0];
        assert_eq!(row["id"], "i\u{9b}d");
        assert_eq!(row["dir"], "/code/\u{7f}\u{9b}31m");
    }

    #[test]
    fn one_file_that_breaks_the_reader_does_not_take_others_with_it() {
        let files: Vec<PathBuf> = (0..60).map(|n| n.to_string().into()).collect();
        let found = read_all(&files, |file| {
            let id = file.to_str().unwrap();
            assert!(id.parse::<u32>().unwrap() >= 40, "made up");
            Ok(Some(session(id, "", "hi", "/")))
        });
        assert_eq!(found.len(), 20);
    }

    #[test]
    fn one_that_changed_less_than_a_minute_ago_may_be_running() {
        let changed = |changed: u64| {
            let session = SavedSession {
                changed,
                ..session("1", "", "hi", "/")
            };
            session.may_be_running(100_000)
        };
        assert!(changed(100_000));
        assert!(changed(99_941));
        assert!(!changed(99_940));
        assert!(changed(100_500), "a clock that was set back says nothing");
    }
}
