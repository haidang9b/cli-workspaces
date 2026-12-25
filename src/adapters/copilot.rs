use std::path::{Path, PathBuf};
use std::{fs, io};

use serde::Deserialize;
use serde_json::{Value, json};

use super::{Adapter, KnownPath, ServersFile, Syntax, ToolId, entries, seconds, with_filled};
use crate::history::{Ends, SavedSession, read_all};
use crate::paths::Paths;
use crate::sync::{Server, ServerKind};

/// GitHub Copilot CLI (`copilot`). Data dir `~/.copilot` verified on this machine;
/// sessions are `session-state/<uuid>/events.jsonl` + `workspace.yaml`.
pub struct Copilot;

impl Adapter for Copilot {
    fn id(&self) -> ToolId {
        ToolId::Copilot
    }

    fn display_name(&self) -> &'static str {
        "GitHub Copilot CLI"
    }

    fn known_paths(&self, paths: &Paths) -> Vec<KnownPath> {
        vec![
            KnownPath::file("settings", paths.in_home(".copilot/settings.json")),
            KnownPath::file("config", paths.in_home(".copilot/config.json")),
            KnownPath::file("MCP servers", paths.in_home(".copilot/mcp-config.json")),
            KnownPath::dir("sessions", paths.in_home(".copilot/session-state")),
        ]
    }

    fn api_key_vars(&self) -> &'static [&'static str] {
        &["GH_TOKEN", "GITHUB_TOKEN"]
    }

    /// Takes the place of `~/.copilot`, sessions and all.
    fn config_dir_var(&self) -> Option<&'static str> {
        Some("COPILOT_HOME")
    }

    /// It may keep its login in the system's keychain instead. Nobody has
    /// tried two such dirs with the real one yet.
    fn config_dir_has_login(&self) -> bool {
        false
    }

    fn config_dir_name(&self) -> &'static str {
        ".copilot"
    }

    /// By its docs; not tried.
    fn instructions_file(&self) -> Option<&'static str> {
        Some("copilot-instructions.md")
    }

    /// By its docs; not tried.
    fn servers_file(&self) -> Option<ServersFile> {
        Some(ServersFile {
            name: "mcp-config.json",
            syntax: Syntax::Json,
            key: "mcpServers",
            entry: server_entry,
        })
    }

    /// Without a keychain, Copilot CLI keeps its token in `config.json`.
    fn login_files(&self) -> &'static [&'static str] {
        &["config.json", "session-store.db"]
    }

    /// `session-state/<id>/events.jsonl`, one JSON event a line, and
    /// `workspace.yaml` about it. No database is ever opened.
    fn saved_sessions(&self, config_dir: &Path) -> Vec<SavedSession> {
        let files: Vec<PathBuf> = entries(&config_dir.join("session-state"))
            .iter()
            .map(|session| session.join("events.jsonl"))
            .collect();
        read_all(&files, read_session)
    }

    fn lists_saved_sessions(&self) -> bool {
        true
    }

    // `resume_spec` is left out: that `copilot --resume <id>` goes on with one,
    // also when VS Code made it, couldn't be checked yet.
}

/// In its docs: "Configuration values support shell-style environment variable
/// expansion". `tools` says which of the server's it may use.
fn server_entry(server: &Server) -> Value {
    let variable = |name: &str| format!("${{{name}}}");
    match &server.kind {
        ServerKind::Program { command, args, .. } => with_filled(
            json!({"type": "local", "command": command, "args": args}),
            [
                ("env", Value::from_iter(server.env_with(variable))),
                ("tools", json!(["*"])),
            ],
        ),
        ServerKind::Address { url, .. } => with_filled(
            json!({"type": "http", "url": url}),
            [
                ("headers", Value::from_iter(server.headers_with(variable))),
                ("tools", json!(["*"])),
            ],
        ),
    }
}

/// What every event has. What is in its `data` depends on its type.
#[derive(Deserialize)]
struct Event {
    #[serde(rename = "type")]
    kind: String,
    /// Such as `2026-03-01T10:00:20.500Z`.
    timestamp: Option<String>,
}

impl Event {
    fn time(&self) -> Option<u64> {
        seconds(self.timestamp.as_deref()?)
    }
}

/// An event, read once more for its `data`.
#[derive(Deserialize)]
struct With<T> {
    data: T,
}

/// `session.start`
#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Started {
    context: Option<Context>,
    /// Only in one Copilot runs by itself, after the one it names has ended.
    detached_from_spawning_parent_session_id: Option<String>,
}

#[derive(Deserialize)]
struct Context {
    cwd: Option<PathBuf>,
}

/// `user.message`
#[derive(Deserialize)]
struct Sent {
    /// As it is shown. `transformedContent` has what Copilot made of it.
    content: String,
    /// Where it comes from: `user`, `skill-pdf` for the text of a skill,
    /// `agent-7` for what one agent asks another. Often it doesn't say.
    source: Option<String>,
}

impl Sent {
    /// What the user typed, if it's a message of theirs.
    fn typed(&self) -> Option<String> {
        let source = self.source.as_deref().unwrap_or_default();
        let text = self.content.trim();
        let hidden = source.starts_with("skill-") || source.starts_with("agent-");
        (!hidden && !text.is_empty()).then(|| text.to_owned())
    }
}

fn read_session(file: &Path) -> io::Result<Option<SavedSession>> {
    let Some(dir) = file.parent() else {
        return Ok(None);
    };
    // Not the one in the file: a fork may start with what it was forked from.
    let Some(id) = dir.file_name().and_then(|name| name.to_str()) else {
        return Ok(None);
    };
    let ends = match Ends::read(file) {
        // Nothing was said in it yet. Many have only a lock in them.
        Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(None),
        ends => ends?,
    };
    let (mut started, mut prompt) = (Started::default(), None);
    let mut broken = 0;
    for line in ends.first_lines() {
        let kind = parse(line, &mut broken).map(|event: Event| event.kind);
        match kind.as_deref() {
            Some("session.start") => {
                if let Some(With { data }) = parse(line, &mut broken) {
                    started = data;
                }
            }
            Some("user.message") if prompt.is_none() => {
                let sent = parse(line, &mut broken);
                prompt = sent.and_then(|With::<Sent> { data }| data.typed());
            }
            _ => {}
        }
    }
    let mut broken_at_end = 0;
    let last: Vec<Event> = ends
        .last_lines()
        .filter_map(|line| parse(line, &mut broken_at_end))
        .collect();
    if !ends.whole() {
        broken += broken_at_end; // else they are the same lines
    }
    if broken > 0 {
        // Not why: serde's messages quote what they choke on.
        tracing::debug!(file = %file.display(), lines = broken, "skipping lines of a saved session");
    }
    if started.detached_from_spawning_parent_session_id.is_some() {
        return Ok(None);
    }
    // Else there may be one in what wasn't read, or in a broken line.
    if prompt.is_none() && ends.whole() && broken == 0 {
        return Ok(None);
    }
    let about = read_about(&dir.join("workspace.yaml"));
    // Not when it was closed, which can be much later.
    let is_message =
        |event: &&Event| matches!(event.kind.as_str(), "user.message" | "assistant.message");
    let last_message = last.iter().filter(is_message).find_map(Event::time);
    let last_event = || last.iter().find_map(Event::time);
    Ok(Some(SavedSession {
        tool: ToolId::Copilot,
        id: id.to_owned(),
        name: value(&about, "name"),
        prompt,
        dir: value(&about, "cwd")
            .map(PathBuf::from)
            .or_else(|| started.context?.cwd),
        used: last_message.or_else(last_event).unwrap_or(ends.modified),
        changed: ends.modified,
        starts: Vec::new(),
    }))
}

/// What a line has to say. One that isn't understood, or is only half written, adds to `broken`.
fn parse<'a, T: Deserialize<'a>>(line: &'a [u8], broken: &mut usize) -> Option<T> {
    let parsed = serde_json::from_slice(line).ok();
    if parsed.is_none() && !line.trim_ascii().is_empty() {
        *broken += 1;
    }
    parsed
}

/// All of `workspace.yaml`, a few short lines. Nothing when it can't be read:
/// the events say enough without it.
fn read_about(file: &Path) -> String {
    fs::read_to_string(file).unwrap_or_else(|err| {
        tracing::debug!(file = %file.display(), %err, "skipping what is said about a saved session");
        String::new()
    })
}

/// What `key` says in a YAML file of `key: value` lines, the only kind of YAML
/// Copilot writes there. `None` when it says nothing, or we can't tell what.
fn value(yaml: &str, key: &str) -> Option<String> {
    let mut lines = yaml.lines();
    let first = lines
        .find_map(|line| line.strip_prefix(key)?.strip_prefix(':'))?
        .trim();
    // A long value may go on in the next lines, further to the right.
    let more: Vec<&str> = lines
        .take_while(|line| line.starts_with(' '))
        .map(str::trim)
        .collect();
    let folded = [&[first], &more[..]].concat().join(" ");
    let text = match first.chars().next()? {
        '|' => more.join("\n"),
        '>' => more.join(" "),
        // What JSON can't read, such as `\x41`, is rare enough to do without.
        '"' => serde_json::from_str(&folded).ok()?,
        '\'' => {
            let inside = folded.strip_prefix('\'')?.strip_suffix('\'')?;
            inside.replace("''", "'")
        }
        _ if folded == "null" => return None,
        _ => folded,
    };
    (!text.is_empty()).then_some(text)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::launcher::resume_plan;

    /// A session as Copilot saves it, with everything in it made up.
    const ABOUT: &str = include_str!(
        "../../tests/fixtures/copilot/0c000000-0000-4000-8000-000000000001/workspace.yaml"
    );
    const EVENTS: &str = include_str!(
        "../../tests/fixtures/copilot/0c000000-0000-4000-8000-000000000001/events.jsonl"
    );
    const ID: &str = "0c000000-0000-4000-8000-000000000001";

    /// A temp config dir with sessions in it.
    struct Saved(tempfile::TempDir);

    impl Saved {
        fn new() -> Self {
            Self(tempfile::tempdir().unwrap())
        }

        /// Save `text` in `relative`, below the config dir.
        fn write(&self, relative: &str, text: impl AsRef<[u8]>) -> PathBuf {
            let file = self.0.path().join(relative);
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(&file, text).unwrap();
            file
        }

        fn about(&self, text: &str) {
            self.write(&format!("session-state/{ID}/workspace.yaml"), text);
        }

        fn events(&self, text: impl AsRef<[u8]>) -> PathBuf {
            self.write(&format!("session-state/{ID}/events.jsonl"), text)
        }

        fn list(&self) -> Vec<SavedSession> {
            Copilot.saved_sessions(self.0.path())
        }

        /// The only one there is.
        fn only(&self) -> SavedSession {
            let all = self.list();
            assert_eq!(all.len(), 1, "{all:?}");
            all.into_iter().next().unwrap()
        }
    }

    /// `text` without the lines that have `word` in them.
    fn without(text: &str, word: &str) -> String {
        let lines: Vec<&str> = text.lines().filter(|line| !line.contains(word)).collect();
        assert!(lines.len() < text.lines().count(), "no {word}");
        lines.join("\n") + "\n"
    }

    #[test]
    fn a_saved_session_is_called_what_copilot_calls_it_then_by_its_first_prompt() {
        let saved = Saved::new();
        saved.about(ABOUT);
        saved.events(EVENTS);
        let session = saved.only();
        assert_eq!((session.tool, session.id.as_str()), (ToolId::Copilot, ID));
        assert_eq!(session.title(), "Fix the login test");
        assert_eq!(session.dir, Some(r"D:\code\shop".into()));

        saved.about(&without(ABOUT, "name: Fix"));
        assert_eq!(saved.only().title(), "the login test fails on Windows");
    }

    #[test]
    fn a_title_or_a_directory_reads_the_same_however_yaml_writes_it() {
        let saved = Saved::new();
        saved.events(EVENTS);
        let rest = without(ABOUT, "name: Fix").replace("cwd: ", "was: ");
        let read = |lines: &str| {
            saved.about(&format!("{lines}\n{rest}"));
            let session = saved.only();
            (session.title(), session.dir)
        };
        for (written, title) in [
            ("name: Sửa trang Đà Nẵng", "Sửa trang Đà Nẵng"),
            ("name: C# isn't slow", "C# isn't slow"),
            ("name: 'Fix: it''s slow'", "Fix: it's slow"),
            (r#"name: "Fix: \"slow\" caf\u00e9""#, r#"Fix: "slow" café"#),
            ("name: >-\n  Fix the\n  login test", "Fix the login test"),
            (
                "name: |-\n  Fix the login test\n  and more",
                "Fix the login test",
            ),
            ("name: Fix the\n  login test", "Fix the login test"),
            ("name: \"Fix: the\n  login test\"", "Fix: the login test"),
            // Nothing there, or nothing we understand: the first prompt.
            ("name:", "the login test fails on Windows"),
            ("name: ''", "the login test fails on Windows"),
            ("name: null", "the login test fails on Windows"),
            ("name: \"Fix", "the login test fails on Windows"),
            (
                "  name: of something else",
                "the login test fails on Windows",
            ),
        ] {
            assert_eq!(read(written).0, title, "{written}");
        }
        for (written, dir) in [
            (r"cwd: D:\code\my shop", r"D:\code\my shop"),
            ("cwd: 'D:\\code\\shop #1'", r"D:\code\shop #1"),
            (r#"cwd: "D:\\code\\shop #1""#, r"D:\code\shop #1"),
            ("cwd: /code/shop\r", "/code/shop"),
        ] {
            assert_eq!(read(written).1, Some(dir.into()), "{written}");
        }
    }

    /// An event of `kind` with `data`.
    fn event(kind: &str, data: &str) -> String {
        format!(r#"{{"type":"{kind}","data":{data},"timestamp":"2026-03-01T10:00:00.000Z"}}"#)
            + "\n"
    }

    #[test]
    fn sessions_without_a_prompt_from_the_user_are_left_out() {
        let saved = Saved::new();
        // Most directories have nothing but a lock in them.
        saved.write("session-state/0c1/session.lock", "");
        saved.write("session-state/0c2/workspace.yaml", ABOUT);
        saved.write("session-state/stray.txt", EVENTS);
        assert_eq!(saved.list(), []);

        let titles = |events: &str| -> Vec<String> {
            saved.events(events);
            saved.list().iter().map(SavedSession::title).collect()
        };
        let start = event("session.start", "{}");
        let hello = event("user.message", r#"{"content":"hello"}"#);
        assert!(titles(&(start.clone() + &event("assistant.message", "{}"))).is_empty());
        assert!(titles(&(start.clone() + "\n\n")).is_empty(), "blank lines");
        let empty = event("user.message", r#"{"content":" \n"}"#);
        assert!(titles(&(start.clone() + &empty)).is_empty());
        assert_eq!(titles(&(start.clone() + &empty + &hello)), ["hello"]);

        // Messages that are in the user's place, but not theirs.
        for source in ["skill-pdf", "agent-7"] {
            let data = format!(r#"{{"content":"made up","source":"{source}"}}"#);
            let hidden = start.clone() + &event("user.message", &data);
            assert!(titles(&hidden).is_empty(), "{source}");
            assert_eq!(titles(&(hidden + &hello)), ["hello"], "{source}");
        }
        let user = event("user.message", r#"{"content":"typed","source":"user"}"#);
        assert_eq!(titles(&(start + &user)), ["typed"]);

        // Copilot's own, after another session has ended.
        let own = r#"{"detachedFromSpawningParentSessionId":"0c1"}"#;
        assert!(titles(&(event("session.start", own) + &hello)).is_empty());
    }

    #[test]
    fn one_with_something_broken_in_it_is_still_listed() {
        let saved = Saved::new();
        let hello = event("user.message", r#"{"content":"hello"}"#);
        let start = event("session.start", r#"{"context":{"cwd":"/code/web"}}"#);

        // Without a word about it, or with one we can't read: what the events say.
        saved.events(start.clone() + &hello);
        assert_eq!(saved.only().title(), "hello");
        assert_eq!(saved.only().dir, Some("/code/web".into()));
        saved.write(&format!("session-state/{ID}/workspace.yaml"), b"cwd: \xff");
        assert_eq!(saved.only().dir, Some("/code/web".into()));
        saved.about("cwd: /code/shop\n");
        assert_eq!(saved.only().dir, Some("/code/shop".into()));

        saved.events(format!("no json\n{start}{hello}{{\"type\":\"user.mes"));
        assert_eq!(saved.only().title(), "hello");
        // The only prompt can't be read: cut off, or in a shape we don't know.
        for line in [
            r#"{"type":"user.message","data":{"content":"hel"#,
            r#"{"type":"user.message","data":{"content":["hello"]}}"#,
        ] {
            saved.events(start.clone() + line);
            assert_eq!(saved.only().title(), ID, "{line}");
        }

        // One that can't be read at all doesn't hide the others.
        std::fs::create_dir_all(saved.0.path().join("session-state/0c1/events.jsonl")).unwrap();
        assert_eq!(saved.only().id, ID);
    }

    #[test]
    fn it_was_last_used_when_the_last_message_came() {
        let saved = Saved::new();
        // At 10:00:20. Closed, and last written to, an hour later.
        let file = saved.events(EVENTS);
        let written = std::time::Duration::from_secs(1_772_362_800);
        let file = std::fs::File::options().write(true).open(file).unwrap();
        file.set_modified(std::time::UNIX_EPOCH + written).unwrap();
        let session = saved.only();
        assert_eq!(session.used, 1_772_359_220);
        assert_eq!(session.changed, 1_772_362_800);
    }

    #[test]
    fn only_the_start_and_the_end_of_a_big_file_are_read() {
        let saved = Saved::new();
        let big = |end: &str| {
            let output = format!("{{\"output\":\"{}\"}}", "x".repeat(2_500_000));
            let half = event("tool.execution_complete", &output);
            let hello = event("user.message", r#"{"content":"the first prompt"}"#);
            saved.events(event("session.start", "{}") + &hello + &half + &half + end);
            saved.only()
        };
        let at = |kind: &str| event(kind, "{}").replace("10:00:00.000Z", "10:00:20.500Z");
        let session = big(&at("assistant.message"));
        assert_eq!(session.title(), "the first prompt");
        assert_eq!(session.used, 1_772_359_220);
        // No message in what was read of the end: the last thing that happened.
        assert_eq!(big(&at("tool.execution_start")).used, 1_772_359_220);
        // Nothing with a date there: the one at the start says nothing about now.
        let session = big("");
        assert_eq!(session.used, session.changed);

        // A first prompt further on isn't found, but the session is.
        let long = format!("{{\"content\":\"{}\"}}", "x".repeat(200_000));
        let hello = event("user.message", r#"{"content":"too far on"}"#);
        saved.events(event("system.message", &long) + &hello + &at("assistant.message"));
        assert_eq!(saved.only().title(), ID);
    }

    #[test]
    fn resuming_one_is_refused_for_all_of_copilots_at_once() {
        let saved = Saved::new();
        saved.events(EVENTS);
        let session = SavedSession {
            dir: Some(saved.0.path().to_owned()),
            ..saved.only()
        };
        for program in [None, Some(PathBuf::from("copilot"))] {
            let err = resume_plan(&session, |_| program.clone()).unwrap_err();
            assert_eq!(
                err.to_string(),
                "CLI Workspaces can't resume the saved sessions of GitHub Copilot CLI yet"
            );
        }
    }
}
