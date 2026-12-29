use std::ffi::OsString;
use std::io;
use std::path::{Path, PathBuf};

use serde::Deserialize;

use super::{Adapter, KnownPath, ServerCommands, ToolId, entries, seconds};
use crate::history::{Ends, SavedSession, read_all};
use crate::paths::Paths;
use crate::sync::{Server, ServerKind};

/// Claude Code (`claude`). Verified on 2.1.345: native `claude.exe` in `~\.local\bin`.
pub struct Claude;

impl Adapter for Claude {
    fn id(&self) -> ToolId {
        ToolId::Claude
    }

    fn display_name(&self) -> &'static str {
        "Claude Code"
    }

    fn known_paths(&self, paths: &Paths) -> Vec<KnownPath> {
        vec![
            KnownPath::file("settings", paths.in_home(".claude/settings.json")),
            KnownPath::file("user state + MCP", paths.in_home(".claude.json")),
            KnownPath::dir("sessions", paths.in_home(".claude/projects")),
        ]
    }

    fn api_key_vars(&self) -> &'static [&'static str] {
        &["ANTHROPIC_API_KEY"]
    }

    fn config_dir_var(&self) -> Option<&'static str> {
        Some("CLAUDE_CONFIG_DIR")
    }

    fn config_dir_name(&self) -> &'static str {
        ".claude"
    }

    fn instructions_file(&self) -> Option<&'static str> {
        Some("CLAUDE.md")
    }

    /// They are in `.claude.json`, which is never opened.
    fn server_commands(&self) -> Option<ServerCommands> {
        Some(ServerCommands {
            add: add_server,
            remove: |name| words(&["mcp", "remove", "--scope", "user", name]),
            remove_forgets_sign_in: true, // by its docs
        })
    }

    /// By its docs. Two more have a space in them, which no shared one can have.
    fn reserved_server_names(&self) -> &'static [&'static str] {
        &["workspace", "claude-in-chrome", "computer-use"]
    }

    /// What happened in the session so far, written three minutes after its last
    /// turn when the terminal has lost the focus (its docs; how it starts is
    /// from a bug report, not seen here).
    fn asides(&self) -> &'static [&'static str] {
        &["※ recap:"]
    }

    /// `.claude.json` can hold an API key, and so can its backups.
    fn login_files(&self) -> &'static [&'static str] {
        &[".credentials.json", ".claude.json"]
    }

    /// `projects/<directory, with every other character than a-z and 0-9 as '-'>/<id>.jsonl`,
    /// one JSON record a line.
    fn saved_sessions(&self, config_dir: &Path) -> Vec<SavedSession> {
        let files: Vec<PathBuf> = entries(&config_dir.join("projects"))
            .iter()
            .flat_map(|project| entries(project))
            .filter(|file| file.extension().is_some_and(|ext| ext == "jsonl"))
            .collect();
        read_all(&files, read_session)
    }

    fn lists_saved_sessions(&self) -> bool {
        true
    }

    fn resumes_saved_sessions(&self) -> bool {
        true
    }

    /// It looks for the id among those of the directory it's started in first.
    fn resume_spec(&self, session: &SavedSession) -> Option<Vec<OsString>> {
        Some(vec!["--resume".into(), session.id.clone().into()])
    }
}

/// `${NAME}` stands for a variable. `--env` and `--header` take all that comes
/// after them, up to the next option, so the name can't follow one of those.
fn add_server(server: &Server) -> Vec<String> {
    let variable = |name: &str| format!("${{{name}}}");
    let mut add = words(&["mcp", "add", "--scope", "user"]);
    match &server.kind {
        ServerKind::Program { command, args, .. } => {
            for (name, value) in server.env_with(variable) {
                add.extend(["--env".to_owned(), format!("{name}={value}")]);
            }
            add.extend(words(&[
                "--transport",
                "stdio",
                &server.name,
                "--",
                command,
            ]));
            add.extend(args.iter().cloned());
        }
        ServerKind::Address { url, .. } => {
            for (name, value) in server.headers_with(variable) {
                add.extend(["--header".to_owned(), format!("{name}: {value}")]);
            }
            add.extend(words(&["--transport", "http", &server.name, url]));
        }
    }
    add
}

fn words(words: &[&str]) -> Vec<String> {
    words.iter().map(|word| (*word).to_owned()).collect()
}

/// The fields of a record we look at. The rest, a message's text above all, is skipped over.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Record {
    #[serde(rename = "type", default)]
    kind: String,
    /// Not typed by the user: a caveat, a skill's text.
    is_meta: Option<bool>,
    /// Between Claude Code and one of its subagents.
    is_sidechain: Option<bool>,
    /// How it was started: `cli`, `claude-vscode`, `sdk-cli` for `claude -p`, `sdk-...`.
    entrypoint: Option<String>,
    /// The directory it works in at that moment.
    cwd: Option<PathBuf>,
    /// Where `/cd` moved the session.
    relocated_cwd: Option<PathBuf>,
    /// Such as `2026-03-01T10:00:20.500Z`.
    timestamp: Option<String>,
    /// The name the user gave it with `/rename`: seen in the program, not in a file yet.
    custom_title: Option<String>,
    /// The title Claude Code made up.
    ai_title: Option<String>,
}

/// A `user` record, read once more for what was typed.
#[derive(Deserialize)]
struct UserRecord {
    message: Message,
}

#[derive(Deserialize)]
struct Message {
    content: Content,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Content {
    Text(String),
    Parts(Vec<Part>),
}

#[derive(Deserialize)]
struct Part {
    text: Option<String>,
}

/// The record in a line. One that isn't understood, or is only half written, adds to `broken`.
fn parse(line: &[u8], broken: &mut usize) -> Option<Record> {
    let record = serde_json::from_slice(line).ok();
    if record.is_none() && !line.trim_ascii().is_empty() {
        *broken += 1;
    }
    record
}

fn read_session(file: &Path) -> io::Result<Option<SavedSession>> {
    let Some(id) = file.file_stem().and_then(|stem| stem.to_str()) else {
        return Ok(None);
    };
    let ends = Ends::read(file)?;
    let (mut broken, mut broken_at_end) = (0, 0);
    let first: Vec<(Record, &[u8])> = ends
        .first_lines()
        .filter_map(|line| Some((parse(line, &mut broken)?, line)))
        .collect();
    let last: Vec<Record> = ends
        .last_lines()
        .filter_map(|line| parse(line, &mut broken_at_end))
        .collect();
    if !ends.whole() {
        broken += broken_at_end; // else they are the same lines
    }
    let mut prompt = None;
    for (record, line) in &first {
        let by_user = record.is_meta != Some(true) && record.is_sidechain != Some(true);
        if record.kind == "user" && by_user && prompt.is_none() {
            match typed_in(line) {
                Ok(typed) => prompt = typed,
                Err(_) => broken += 1,
            }
        }
    }
    if broken > 0 {
        // Not why: serde's messages quote what they choke on.
        tracing::debug!(file = %file.display(), lines = broken, "skipping lines of a saved session");
    }

    let records = || first.iter().map(|(record, _)| record).chain(&last);
    if all(records().filter_map(|record| Some(record.entrypoint.as_deref()?.starts_with("sdk")))) {
        return Ok(None); // no person took part
    }
    if all(records().filter_map(|record| record.is_sidechain)) {
        return Ok(None); // a subagent's own
    }
    // Without one in what was read, there may still be one further on, or in a broken line.
    if prompt.is_none() && ends.whole() && broken == 0 {
        return Ok(None);
    }
    let from_the_end = || {
        last.iter()
            .chain(first.iter().rev().map(|(record, _)| record))
    };
    let latest = |title: fn(&Record) -> Option<&String>| from_the_end().find_map(title);
    Ok(Some(SavedSession {
        tool: ToolId::Claude,
        id: id.to_owned(),
        name: latest(|record| record.custom_title.as_ref())
            .or_else(|| latest(|record| record.ai_title.as_ref()))
            .cloned(),
        prompt,
        dir: directory(file, records()),
        used: last
            .iter()
            .find_map(|record| seconds(record.timestamp.as_deref()?))
            .unwrap_or(ends.modified),
        changed: ends.modified,
        starts: Vec::new(),
    }))
}

/// Whether there are any, and all of them say yes.
fn all(mut answers: impl Iterator<Item = bool>) -> bool {
    answers
        .next()
        .is_some_and(|first| first && answers.all(|answer| answer))
}

/// The directory a session belongs to: of those it mentions, the one its
/// project is named after. Claude Code can work in other ones too.
fn directory<'a>(file: &Path, records: impl Iterator<Item = &'a Record>) -> Option<PathBuf> {
    let project = file.parent()?.file_name()?.to_str()?;
    let mut mentioned = records
        .flat_map(|record| [&record.cwd, &record.relocated_cwd])
        .flatten()
        .peekable();
    let first = mentioned.peek().copied();
    mentioned
        .find(|dir| project_name(dir).eq_ignore_ascii_case(project))
        .or(first)
        .cloned()
}

/// What Claude Code calls the project of `dir`, under `projects/`.
fn project_name(dir: &Path) -> String {
    let keep = |c: char| if c.is_ascii_alphanumeric() { c } else { '-' };
    dir.to_string_lossy().chars().map(keep).collect()
}

/// What the user typed in a `user` record, if anything.
fn typed_in(line: &[u8]) -> serde_json::Result<Option<String>> {
    let record: UserRecord = serde_json::from_slice(line)?;
    Ok(match record.message.content {
        Content::Text(text) => typed(&text),
        Content::Parts(parts) => parts
            .iter()
            .find_map(|part| typed(part.text.as_deref().unwrap_or_default())),
    })
}

/// `text` as the user typed it, without what Claude Code puts around it.
/// `None` when it's something else, such as the output of a command.
fn typed(text: &str) -> Option<String> {
    let text = text.trim();
    let other = ["<command-name>", "<local-command-", "<ide_", "<bash-"];
    if text.is_empty() || other.iter().any(|tag| text.starts_with(tag)) {
        return None;
    }
    if text.starts_with("<command-message>") {
        // A skill or a command of the user's own, such as `/build docs/a.md`.
        let name = between(text, "<command-name>", "</command-name>")?;
        let args = between(text, "<command-args>", "</command-args>").unwrap_or_default();
        return Some(format!("{name} {args}").trim_end().to_owned());
    }
    let pasted = ["<pasted_content", "</pasted_content"];
    let lines: Vec<&str> = text
        .lines()
        .filter(|line| !pasted.iter().any(|tag| line.starts_with(tag)))
        .collect();
    Some(lines.join("\n"))
}

fn between<'a>(text: &'a str, start: &str, end: &str) -> Option<&'a str> {
    let (_, rest) = text.split_once(start)?;
    Some(rest.split_once(end)?.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A session as Claude Code 2.1.345 saves it, with everything in it made up.
    const TITLED: &str = include_str!("../../tests/fixtures/claude/titled.jsonl");
    const ID: &str = "0a000000-0000-4000-8000-000000000001";

    /// A temp config dir with session files in it.
    struct Saved(tempfile::TempDir);

    impl Saved {
        fn new() -> Self {
            Self(tempfile::tempdir().unwrap())
        }

        /// Save `text` as the session `id` of a project.
        fn file(&self, project: &str, id: &str, text: impl AsRef<[u8]>) -> PathBuf {
            let dir = self.0.path().join("projects").join(project);
            std::fs::create_dir_all(&dir).unwrap();
            let file = dir.join(format!("{id}.jsonl"));
            std::fs::write(&file, text).unwrap();
            file
        }

        fn list(&self) -> Vec<SavedSession> {
            Claude.saved_sessions(self.0.path())
        }

        /// The only one there is.
        fn only(&self) -> SavedSession {
            let all = self.list();
            assert_eq!(all.len(), 1, "{all:?}");
            all.into_iter().next().unwrap()
        }
    }

    /// One user record, as short as it gets.
    fn prompt(content: &str) -> String {
        let content = serde_json::to_string(content).unwrap();
        format!(
            r#"{{"type":"user","message":{{"role":"user","content":{content}}},"entrypoint":"cli","cwd":"/code/api","timestamp":"2026-03-01T10:00:00.000Z"}}"#
        ) + "\n"
    }

    #[test]
    fn a_saved_session_is_called_what_claude_calls_it_then_by_its_first_prompt() {
        let saved = Saved::new();
        saved.file("D--code-shop-api", ID, TITLED);
        let session = saved.only();
        assert_eq!(session.id, ID);
        assert_eq!(session.title(), "Fix the login test", "the latest title");

        let lines: Vec<&str> = TITLED.lines().filter(|l| !l.contains("ai-title")).collect();
        saved.file("D--code-shop-api", ID, lines.join("\n"));
        assert_eq!(saved.only().title(), "the login test fails on Windows");
    }

    fn title(text: &str) -> String {
        format!("{{\"type\":\"ai-title\",\"aiTitle\":\"{text}\"}}\n")
    }

    #[test]
    fn a_name_given_with_rename_wins_over_a_made_up_title() {
        let saved = Saved::new();
        let renamed = r#"{"type":"custom-title","customTitle":"login work"}"#;
        let text = prompt("hello") + renamed + "\n" + &title("Greeting") + &filler(10);
        saved.file("-code-api", ID, text);
        assert_eq!(saved.only().title(), "login work");

        // Renamed at the start of a long session.
        let text = prompt("hello") + renamed + "\n" + &filler(300_000) + &title("Greeting");
        saved.file("-code-api", ID, text);
        assert_eq!(saved.only().title(), "login work");
    }

    #[test]
    fn a_prompt_reads_as_it_was_typed() {
        let saved = Saved::new();
        let called = |content: &str| {
            saved.file("-code-api", ID, prompt(content));
            saved.only().title()
        };
        let command =
            "<command-message>build</command-message>\n<command-name>/build</command-name>";
        let with = format!("{command}\n<command-args>docs/a.md now</command-args>");
        assert_eq!(called(&with), "/build docs/a.md now");
        assert_eq!(called(command), "/build");
        let pasted =
            "<pasted_content id=\"7\">\nerror: no such file\n</pasted_content>\nwhat is this?";
        assert_eq!(called(pasted), "error: no such file");
        assert_eq!(
            called("<!-- a comment --> tidy this"),
            "<!-- a comment --> tidy this"
        );

        let parts = r#"[{"type":"text","text":"<ide_opened_file>a.rs</ide_opened_file>"},
            {"type":"image"},{"type":"text","text":"explain this"}]"#;
        let line = prompt("x").replace("\"x\"", &parts.replace('\n', ""));
        saved.file("-code-api", ID, line);
        assert_eq!(saved.only().title(), "explain this");
    }

    #[test]
    fn a_file_with_broken_lines_is_still_listed() {
        let saved = Saved::new();
        // The only prompt can't be read: cut off, or in a shape we don't know.
        let cut = prompt("hello").replace("}\n", "\n");
        saved.file("-code-api", ID, cut + &title("Greeting"));
        assert_eq!(saved.only().title(), "Greeting");
        let odd = prompt("hello").replace("\"hello\"", "{\"text\":\"hello\"}");
        saved.file("-code-api", ID, odd + &title("Greeting"));
        assert_eq!(saved.only().title(), "Greeting");
        // And those around a good one.
        saved.file(
            "-code-api",
            ID,
            format!("no json\n\n{}{{\"type\":", prompt("hello")),
        );
        assert_eq!(saved.only().title(), "hello");
        saved.file("-code-api", ID, "\n\n");
        assert_eq!(saved.list(), [], "blank lines aren't broken ones");
    }

    /// A line of no interest, `size` bytes long.
    fn filler(size: usize) -> String {
        format!(
            "{{\"type\":\"assistant\",\"message\":\"{}\"}}\n",
            "x".repeat(size)
        )
    }

    #[test]
    fn only_the_start_and_the_end_of_a_big_file_are_read() {
        let saved = Saved::new();
        let big = |end: &str| {
            let half = filler(2_500_000);
            prompt("the first prompt") + &half + &title("in the middle") + &half + end
        };
        saved.file("-code-api", ID, big(&filler(10)));
        assert_eq!(saved.only().title(), "the first prompt");

        saved.file("-code-api", ID, big(&title("at the end")));
        assert_eq!(saved.only().title(), "at the end");
    }

    #[test]
    fn the_directory_is_the_one_the_session_is_kept_under() {
        let saved = Saved::new();
        // It was in tests/ first, and the drive letter's case comes and goes.
        let first = TITLED.replacen("shop.api\"", "shop.api\\\\tests\"", 1);
        assert!(first.find("tests").unwrap() < first.find("shop.api\"").unwrap());
        saved.file("d--code-shop-api", ID, first);
        assert_eq!(saved.only().dir, Some(r"D:\code\shop.api".into()));

        // Moved to another directory with /cd.
        let saved = Saved::new();
        let moved = r#"{"type":"relocated","relocatedCwd":"/code/web"}"#;
        saved.file("-code-web", ID, prompt("hello") + moved);
        assert_eq!(saved.only().dir, Some("/code/web".into()));

        // A project with a name of its own says nothing: where it started, then.
        let saved = Saved::new();
        saved.file("work", ID, prompt("hello") + moved);
        assert_eq!(saved.only().dir, Some("/code/api".into()));
    }

    #[test]
    fn it_was_last_used_when_the_last_message_came() {
        let saved = Saved::new();
        // 2026-03-01T10:00:20Z. The file is newer: Claude Code writes to it when it exits.
        saved.file("D--code-shop-api", ID, TITLED);
        assert_eq!(saved.only().used, 1_772_359_220);

        let undated = prompt("hello").replace("timestamp", "x");
        let file = saved.file("D--code-shop-api", ID, undated);
        let hour = std::time::Duration::from_secs(1_772_362_800);
        let file = std::fs::File::options().write(true).open(file).unwrap();
        file.set_modified(std::time::UNIX_EPOCH + hour).unwrap();
        assert_eq!(saved.only().used, 1_772_362_800, "the file's own date");
    }

    #[test]
    fn it_changed_when_its_file_did_also_after_the_last_message() {
        let saved = Saved::new();
        let file = saved.file("D--code-shop-api", ID, TITLED);
        let written = std::time::Duration::from_secs(1_772_362_800);
        let file = std::fs::File::options().write(true).open(file).unwrap();
        file.set_modified(std::time::UNIX_EPOCH + written).unwrap();
        let session = saved.only();
        assert_eq!(session.used, 1_772_359_220);
        assert_eq!(session.changed, 1_772_362_800);
    }

    #[test]
    fn sessions_without_a_prompt_or_a_person_are_left_out() {
        let saved = Saved::new();
        let clear = "<command-name>/clear</command-name>\n<command-message>clear</command-message>";
        saved.file("-code-api", "no-prompt", prompt(clear) + &title("Nothing"));
        let subagent =
            prompt("find the file").replace("{\"type\"", "{\"isSidechain\":true,\"type\"");
        saved.file("-code-api", "agent-1", &subagent);
        saved.file("-code-api", "big-agent", subagent + &filler(300_000));
        // Its first line alone is more than what is read at the start.
        let long = prompt(&"x".repeat(100_000)) + &filler(100_000) + &prompt("done");
        let long = long.replace(
            "{\"type\":\"user\"",
            "{\"isSidechain\":true,\"type\":\"user\"",
        );
        saved.file("-code-api", "long-agent", long);
        let shell = "<bash-input>dir</bash-input>";
        saved.file(
            "-code-api",
            "only-shell",
            prompt(shell) + &prompt("<bash-stdout>a.rs</bash-stdout>"),
        );
        let run = |by: &str| prompt("sum up").replace("\"cli\"", &format!("\"{by}\""));
        saved.file("-code-api", "headless", run("sdk-cli"));
        saved.file("-code-api", "sdk", run("sdk-py"));
        assert_eq!(saved.list(), []);

        // Started by a program, then resumed by a person.
        saved.file("-code-api", "resumed", run("sdk-cli") + &prompt("go on"));
        saved.file("-code-api", "editor", run("claude-vscode"));
        // Files that don't say.
        saved.file(
            "-code-api",
            "unknown",
            run("cli").replace("entrypoint", "x"),
        );
        saved.file("-code-api", "far-prompt", filler(300_000) + &prompt("late"));
        let mut listed: Vec<_> = saved.list().into_iter().map(|s| s.id).collect();
        listed.sort();
        assert_eq!(listed, ["editor", "far-prompt", "resumed", "unknown"]);
    }
}
