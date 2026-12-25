use std::cmp::Reverse;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::{fs, io};

use serde::Deserialize;
use serde::de::IgnoredAny;
use serde_json::{Value, json};

use super::{Adapter, KnownPath, ServersFile, Syntax, ToolId, entries, seconds, with_filled};
use crate::history::{Ends, SavedSession, read_all};
use crate::paths::Paths;
use crate::sync::{Server, ServerKind};

/// Gemini CLI (`gemini`). Verified on 0.32.1: npm shim `gemini.cmd` on Windows,
/// `projects.json` maps a project dir to a slug under `tmp/`. How it saves, lists
/// and resumes sessions was read in the source of 0.73.0, not tried.
pub struct Gemini;

impl Adapter for Gemini {
    fn id(&self) -> ToolId {
        ToolId::Gemini
    }

    fn display_name(&self) -> &'static str {
        "Gemini CLI"
    }

    fn known_paths(&self, paths: &Paths) -> Vec<KnownPath> {
        vec![
            KnownPath::file("settings + MCP", paths.in_home(".gemini/settings.json")),
            KnownPath::file("project map", paths.in_home(".gemini/projects.json")),
            KnownPath::dir("sessions", paths.in_home(".gemini/tmp")),
        ]
    }

    fn api_key_vars(&self) -> &'static [&'static str] {
        &["GEMINI_API_KEY"]
    }

    fn config_dir_var(&self) -> Option<&'static str> {
        None
    }

    /// In its docs: "The CLI will create a `.gemini` folder inside this directory."
    fn home_dir_var(&self) -> Option<&'static str> {
        Some("GEMINI_CLI_HOME")
    }

    fn config_dir_name(&self) -> &'static str {
        ".gemini"
    }

    fn instructions_file(&self) -> Option<&'static str> {
        Some("GEMINI.md")
    }

    fn servers_file(&self) -> Option<ServersFile> {
        Some(ServersFile {
            name: "settings.json",
            syntax: Syntax::Json,
            key: "mcpServers",
            entry: server_entry,
        })
    }

    fn login_files(&self) -> &'static [&'static str] {
        &[
            "oauth_creds.json",
            "google_accounts.json",
            "gemini-credentials.json",
            "mcp-oauth-tokens",
        ]
    }

    /// `tmp/<project>/chats/session-<time>-<start of the id>.jsonl`, one JSON record a line.
    fn saved_sessions(&self, config_dir: &Path) -> Vec<SavedSession> {
        let projects = Projects::read(&config_dir.join("projects.json"));
        let chats: HashMap<PathBuf, Option<PathBuf>> = entries(&config_dir.join("tmp"))
            .iter()
            .map(|project| (project.join("chats"), projects.directory(project)))
            .collect();
        let files: Vec<PathBuf> = chats
            .keys()
            .flat_map(|chats| entries(chats))
            .filter(|file| is_session(file))
            .collect();
        without_copies(read_all(&files, |file| {
            let dir = file.parent().and_then(|dir| chats.get(dir)?.clone());
            read_session(file, dir)
        }))
    }

    fn lists_saved_sessions(&self) -> bool {
        true
    }

    fn resumes_saved_sessions(&self) -> bool {
        true
    }

    /// By its whole id, which Gemini looks for among those of the directory
    /// it's started in. It takes `latest` for the newest one, and a number that
    /// is no id for a place in its list: either could be another conversation.
    fn resume_spec(&self, session: &SavedSession) -> Option<Vec<OsString>> {
        let id = &session.id;
        let ambiguous = id == "latest" || id.bytes().all(|byte| byte.is_ascii_digit());
        (!ambiguous).then(|| vec!["--resume".into(), id.into()])
    }
}

/// In its docs a server at an `httpUrl` speaks streamable HTTP, and `$NAME`
/// stands for a variable anywhere in the file. A program gets variables with
/// names such as `*TOKEN*` only when its `env` lists them.
fn server_entry(server: &Server) -> Value {
    let variable = |name: &str| format!("${name}");
    match &server.kind {
        ServerKind::Program { command, args, .. } => with_filled(
            json!({"command": command}),
            [
                ("args", json!(args)),
                ("env", Value::from_iter(server.env_with(variable))),
            ],
        ),
        ServerKind::Address { url, .. } => with_filled(
            json!({"httpUrl": url}),
            [("headers", Value::from_iter(server.headers_with(variable)))],
        ),
    }
}

/// Gemini leaves the old file behind when it changes how or where it saves a
/// session. Of those in one directory it goes on with the one used last.
fn without_copies(mut all: Vec<SavedSession>) -> Vec<SavedSession> {
    // Those without a directory last, to see whether there is one with.
    all.sort_by_key(|session| {
        (
            session.dir.is_none(),
            Reverse((session.used, session.changed)),
        )
    });
    let mut seen: HashMap<String, HashSet<Option<PathBuf>>> = HashMap::new();
    all.retain(|session| {
        let dirs = seen.entry(session.id.clone()).or_default();
        let copy = session.dir.is_none() && !dirs.is_empty();
        dirs.insert(session.dir.clone()) && !copy
    });
    all
}

/// `projects.json`: what Gemini calls the project of each directory it was started in.
#[derive(Default, Deserialize)]
struct Projects {
    projects: BTreeMap<PathBuf, String>,
}

impl Projects {
    fn read(file: &Path) -> Self {
        let read = fs::read(file).ok();
        let known = read.and_then(|text| serde_json::from_slice(&text).ok());
        known.unwrap_or_else(|| {
            tracing::debug!(file = %file.display(), "no list of Gemini CLI's projects");
            Self::default()
        })
    }

    /// The directory that `project` in `tmp/` stands for, as Gemini would find
    /// it: a file in there says so, else the list. `None` when neither does, or
    /// when Gemini, started there, would look in another project.
    fn directory(&self, project: &Path) -> Option<PathBuf> {
        let name = project.file_name()?.to_str()?;
        let root = fs::read_to_string(project.join(".project_root")).unwrap_or_default();
        let root = Path::new(root.trim());
        if root.as_os_str().is_empty() {
            let mut known = self.projects.iter();
            return known.find_map(|(dir, of)| (of == name).then(|| dir.clone()));
        }
        let looks_in = self.projects.get(root).map_or(name, String::as_str);
        (looks_in == name).then(|| root.to_owned())
    }
}

/// Gemini takes no other files for sessions. Those of subagents are deeper down.
fn is_session(file: &Path) -> bool {
    let name = file.file_name().unwrap_or_default().to_string_lossy();
    name.starts_with("session-") && (name.ends_with(".jsonl") || name.ends_with(".json"))
}

/// The fields of a record we look at. The first record is about the session,
/// and most others are messages.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Record {
    // About the session.
    session_id: Option<String>,
    /// `main` or `subagent`.
    kind: Option<String>,
    /// The title Gemini made up.
    summary: Option<String>,
    /// When the last message came, such as `2026-03-01T10:00:20.500Z`.
    last_updated: Option<String>,
    /// All of them until now.
    messages: Option<Vec<Record>>,

    // A message.
    id: Option<String>,
    /// `user`, `gemini`, or something Gemini only showed.
    #[serde(rename = "type")]
    from: Option<String>,
    content: Option<Content>,
    /// What Gemini shows instead when it sent something else.
    display_content: Option<Content>,

    // What came after it.
    /// Something about the session that changed.
    #[serde(rename = "$set")]
    set: Option<Box<Record>>,
    /// The message that was taken back, with all after it.
    #[serde(rename = "$rewindTo")]
    rewind_to: Option<String>,
    #[serde(rename = "$patch")]
    patch: Option<Patch>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Patch {
    /// Messages that aren't part of it anymore.
    #[serde(default)]
    remove_ids: Vec<String>,
}

impl Record {
    /// What it says about the session.
    fn about(&self) -> &Self {
        self.set.as_deref().unwrap_or(self)
    }

    /// The messages in it: itself, or several at once.
    fn messages(&self) -> impl Iterator<Item = &Self> {
        let several = self.about().messages.iter().flatten();
        several.chain([self]).filter(|record| record.id.is_some())
    }

    /// What the user typed, if it's a message of theirs.
    fn typed(&self) -> Option<String> {
        if self.from.as_deref() != Some("user") {
            return None;
        }
        let shown = self.display_content.as_ref();
        let text = shown.or(self.content.as_ref())?.text();
        let text = text.trim();
        (!text.is_empty()).then(|| text.to_owned())
    }

    /// Whether what was sent looks like one of Gemini's own commands.
    fn is_command(&self) -> bool {
        let text = self.content.as_ref().map(Content::text);
        text.is_some_and(|text| text.trim_start().starts_with(['/', '?']))
    }

    /// Whether Gemini would go on from this message: its answer, or a prompt
    /// that isn't a command.
    fn goes_on(&self) -> bool {
        match self.from.as_deref() {
            Some("gemini") => true,
            _ => self.typed().is_some() && !self.is_command(),
        }
    }
}

/// The messages that are still part of the conversation at the end of `records`.
fn left(records: &[Record]) -> Vec<&Record> {
    let mut left: Vec<&Record> = Vec::new();
    for record in records {
        if let Some(id) = &record.rewind_to {
            // Without that message Gemini drops them all.
            let at = left.iter().position(|one| one.id.as_ref() == Some(id));
            left.truncate(at.unwrap_or(0));
        } else if let Some(Patch { remove_ids }) = &record.patch {
            left.retain(|one| !one.id.as_ref().is_some_and(|id| remove_ids.contains(id)));
        } else {
            if record.about().messages.is_some() {
                left.clear();
            }
            left.extend(record.messages());
        }
    }
    left
}

/// What a message says, in one of the ways the Gemini API takes it.
#[derive(Deserialize)]
#[serde(untagged)]
enum Content {
    Text(String),
    Parts(Vec<Content>),
    Part { text: Option<String> },
    Other(IgnoredAny),
}

/// How the parts start that Gemini puts in the user's messages, or before them, by itself.
const ADDED: [&str; 4] = [
    "<session_context>",
    "<hook_context>",
    "Here is the user's editor context as a JSON object",
    "Here is a summary of changes in the user's editor context",
];

impl Content {
    /// Its text, without what Gemini added.
    fn text(&self) -> String {
        let text = match self {
            Content::Parts(parts) => return parts.iter().map(Content::text).collect(),
            Content::Text(text) | Content::Part { text: Some(text) } => text,
            Content::Part { text: None } | Content::Other(_) => "",
        };
        let start = text.trim_start();
        if ADDED.iter().any(|added| start.starts_with(added)) {
            return String::new();
        }
        text.to_owned()
    }
}

fn read_session(file: &Path, dir: Option<PathBuf>) -> io::Result<Option<SavedSession>> {
    let ends = Ends::read(file)?;
    // Before it had one record a line, a session was one record in the same shape.
    let in_one_piece = file.extension().is_some_and(|ext| ext == "json");
    if in_one_piece && !ends.whole() {
        return Err(io::Error::other("too long to be read in one piece"));
    }
    let mut broken = 0;
    let mut parse = |line: &[u8]| -> Option<Record> {
        let record = serde_json::from_slice(line).ok();
        if record.is_none() && !line.trim_ascii().is_empty() {
            broken += 1;
        }
        record
    };
    let first: Vec<Record> = if in_one_piece {
        let lines: Vec<&[u8]> = ends.first_lines().collect();
        parse(&lines.join(&b'\n')).into_iter().collect()
    } else {
        ends.first_lines().filter_map(&mut parse).collect()
    };
    let rest: Vec<Record> = if ends.whole() {
        Vec::new() // they are the same lines
    } else {
        ends.last_lines().filter_map(&mut parse).collect()
    };
    if broken > 0 {
        // Not why: serde's messages quote what they choke on.
        tracing::debug!(file = %file.display(), lines = broken, "skipping lines of a saved session");
    }
    // What it says about the session, the latest first.
    let about = || rest.iter().chain(first.iter().rev()).map(Record::about);
    let Some(id) = about().find_map(|record| record.session_id.clone()) else {
        return Ok(None);
    };
    if about().any(|record| record.kind.as_deref() == Some("subagent")) {
        return Ok(None);
    }
    // The first one ever, also when it was taken back: Gemini's own list has that too.
    let messages = || first.iter().flat_map(Record::messages);
    let prompt = messages()
        .filter(|message| !message.is_command())
        .chain(messages())
        .find_map(Record::typed);
    let nothing_left = || !left(&first).into_iter().any(Record::goes_on);
    // Else there may be one in what wasn't read, or in a broken line.
    if ends.whole() && broken == 0 && (prompt.is_none() || nothing_left()) {
        return Ok(None);
    }
    let at_the_end = if ends.whole() {
        first.len()
    } else {
        rest.len()
    };
    Ok(Some(SavedSession {
        tool: ToolId::Gemini,
        id,
        name: about().find_map(|record| record.summary.clone()),
        prompt,
        dir,
        starts: Vec::new(),
        used: about()
            .take(at_the_end)
            .find_map(|record| seconds(record.last_updated.as_deref()?))
            .unwrap_or(ends.modified),
        changed: ends.modified,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::launcher::resume_plan;

    /// A session as Gemini CLI 0.73.0 saves it, with everything in it made up.
    const TITLED: &str =
        include_str!("../../tests/fixtures/gemini/session-2026-03-01T10-00-0a000000.jsonl");
    const ID: &str = "0a000000-0000-4000-8000-000000000001";

    /// A temp config dir with session files in it.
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

        /// Save `text` as a session of the project `shop`.
        fn file(&self, text: impl AsRef<[u8]>) -> PathBuf {
            self.write(
                "tmp/shop/chats/session-2026-03-01T10-00-0a000000.jsonl",
                text,
            )
        }

        fn list(&self) -> Vec<SavedSession> {
            Gemini.saved_sessions(self.0.path())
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
    fn a_saved_session_is_called_what_gemini_calls_it_then_by_its_first_prompt() {
        let saved = Saved::new();
        saved.file(TITLED);
        let session = saved.only();
        assert_eq!((session.tool, session.id.as_str()), (ToolId::Gemini, ID));
        assert_eq!(session.title(), "Fix the login test");

        saved.file(without(TITLED, "summary"));
        assert_eq!(saved.only().title(), "the login test fails on Windows");
    }

    /// The first record of a session.
    fn started(id: &str) -> String {
        format!(
            r#"{{"sessionId":"{id}","projectHash":"00","startTime":"2026-03-01T10:00:00.000Z","lastUpdated":"2026-03-01T10:00:00.000Z","kind":"main"}}"#
        ) + "\n"
    }

    /// A message, and the change that always comes after one.
    fn message(id: &str, kind: &str, content: &str) -> String {
        format!(
            r#"{{"id":"{id}","timestamp":"2026-03-01T10:00:00.000Z","type":"{kind}","content":{content}}}"#
        ) + "\n"
            + r#"{"$set":{"lastUpdated":"2026-03-01T10:00:00.000Z"}}"#
            + "\n"
    }

    #[test]
    fn a_prompt_reads_as_it_was_typed() {
        let saved = Saved::new();
        let called = |messages: &str| {
            saved.file(started(ID) + messages);
            saved.only().title()
        };
        let user = |content: &str| message("m1", "user", content);
        assert_eq!(called(&user(r#""in one piece""#)), "in one piece");
        assert_eq!(called(&user(r#"["in ",{"text":"parts"}]"#)), "in parts");

        // What Gemini itself puts before and after it.
        let editor = "Here is the user's editor context as a JSON object. This is for your information only.";
        let editor = user(&format!(r#"[{{"text":"{editor}\n```json"}}]"#));
        let change = "Here is a summary of changes in the user's editor context, in JSON format.";
        let change = user(&format!(r#"[{{"text":"{change}"}}]"#));
        let hook = r#"[{"text":"fix it"},{"text":"<hook_context>be nice</hook_context>"}]"#;
        assert_eq!(called(&(editor + &change + &user(hook))), "fix it");
        let answer = r#"[{"functionResponse":{"name":"read_file"}}]"#;
        assert_eq!(called(&(user(answer) + &user(r#""go on""#))), "go on");

        // A command that stands for a longer text.
        let sent =
            user(r#"[{"text":"You are a planner."}],"displayContent":[{"text":"/plan it"}]"#);
        assert_eq!(called(&sent), "/plan it");
    }

    #[test]
    fn the_directory_is_the_one_geminis_project_stands_for() {
        let saved = Saved::new();
        saved.file(TITLED);
        assert_eq!(saved.only().dir, None, "a project Gemini doesn't know");

        let projects = r#"{"projects":{"d:\\code\\shop":"shop","d:\\code\\docs":"docs"}}"#;
        saved.write("projects.json", projects);
        assert_eq!(saved.only().dir, Some(r"d:\code\shop".into()));

        // What the project's own directory says counts for more.
        saved.write("tmp/shop/.project_root", "d:\\code\\web\n");
        assert_eq!(saved.only().dir, Some(r"d:\code\web".into()));

        saved.write("projects.json", "not json");
        assert_eq!(saved.only().dir, Some(r"d:\code\web".into()));

        // Started there, Gemini would look in another project.
        saved.write("projects.json", r#"{"projects":{"d:\\code\\web":"web"}}"#);
        assert_eq!(saved.only().dir, None);
    }

    #[test]
    fn it_was_last_used_when_the_last_message_came() {
        let saved = Saved::new();
        // 2026-03-01T10:00:20Z. The file is newer: its title came when Gemini was started again.
        let file = saved.file(TITLED);
        let written = std::time::Duration::from_secs(1_772_362_800);
        let file = std::fs::File::options().write(true).open(file).unwrap();
        file.set_modified(std::time::UNIX_EPOCH + written).unwrap();
        let session = saved.only();
        assert_eq!(session.used, 1_772_359_220);
        assert_eq!(session.changed, 1_772_362_800);
    }

    /// `$set` as Gemini writes it.
    fn change(what: &str, value: &str) -> String {
        format!("{{\"$set\":{{\"{what}\":\"{value}\"}}}}\n")
    }

    #[test]
    fn only_the_start_and_the_end_of_a_big_file_are_read() {
        let saved = Saved::new();
        let big = |end: &str| {
            let half = message("m2", "gemini", &format!("\"{}\"", "x".repeat(2_500_000)));
            let start = started(ID) + &message("m1", "user", r#""the first prompt""#);
            start + &half + &change("summary", "in the middle") + &half + end
        };
        saved.file(big(&change("lastUpdated", "2026-03-01T10:00:20.500Z")));
        assert_eq!(saved.only().title(), "the first prompt");
        assert_eq!(saved.only().used, 1_772_359_220);

        saved.file(big(&change("summary", "at the end")));
        assert_eq!(saved.only().title(), "at the end");

        // Without a date at the end, the one at the start says nothing about now.
        let undated = big("").replace("lastUpdated", "x");
        saved.file(undated.replacen("\"x\"", "\"lastUpdated\"", 1));
        let session = saved.only();
        assert_eq!(session.used, session.changed);
    }

    #[test]
    fn sessions_geminis_own_list_leaves_out_are_left_out() {
        let saved = Saved::new();
        let user = |id: &str, text: &str| message(id, "user", &format!("\"{text}\""));
        let hello = user("m1", "hello") + &message("m2", "gemini", "\"Hi.\"");
        let listed = |text: String| {
            saved.file(text);
            !saved.list().is_empty()
        };
        assert!(listed(started(ID) + &hello));
        assert!(!listed(started(ID).replace("main", "subagent") + &hello));
        assert!(!listed(hello.clone()), "without an id");

        // Without a message to go on from.
        assert!(!listed(started(ID)));
        assert!(!listed(
            started(ID) + &user("m1", "<session_context>x</session_context>")
        ));
        assert!(!listed(
            started(ID) + &user("m1", "/help") + &user("m2", "?")
        ));
        let answered =
            |prompt: &str| started(ID) + &user("m1", prompt) + &message("m2", "gemini", "\"Hi.\"");
        assert!(listed(answered("/usr/bin is empty")));
        assert_eq!(saved.only().title(), "/usr/bin is empty");
        // Or without a prompt.
        assert!(!listed(started(ID) + &message("m2", "gemini", "\"Hi.\"")));

        // All of it taken back.
        let back = |id: &str| format!("{{\"$rewindTo\":\"{id}\"}}\n");
        assert!(!listed(started(ID) + &hello + &back("m1")));
        assert!(listed(started(ID) + &hello + &back("m2")));
        assert!(
            !listed(started(ID) + &hello + &back("m9")),
            "Gemini then drops all"
        );
        assert!(listed(
            started(ID) + &hello + &back("m1") + &user("m3", "again")
        ));
        assert_eq!(saved.only().title(), "hello", "as in Gemini's own list");
        let all =
            "{\"$set\":{\"messages\":[{\"id\":\"m4\",\"type\":\"user\",\"content\":\"new\"}]}}\n";
        assert!(listed(started(ID) + all));
        assert!(!listed(started(ID) + all + &back("m4")));
        let removed = "{\"$patch\":{\"removeIds\":[\"m1\",\"m2\"]}}\n";
        assert!(!listed(started(ID) + &hello + removed));
        assert!(listed(
            started(ID) + &hello + &user("m3", "a summary") + removed
        ));

        // Not a session's file.
        let saved = Saved::new();
        let text = started(ID) + &hello;
        for name in [
            "a.jsonl",
            "session-1.jsonl.tmp-7",
            "session-2.txt",
            "0a00/b.jsonl",
        ] {
            saved.write(&format!("tmp/shop/chats/{name}"), &text);
        }
        saved.write("tmp/shop/session-3.jsonl", &text);
        assert_eq!(saved.list(), []);
    }

    #[test]
    fn a_file_with_broken_lines_is_still_listed() {
        let saved = Saved::new();
        // The only prompt can't be read: cut off, or in a shape we don't know.
        let titled = |line: &str| started(ID) + line + "\n" + &change("summary", "Greeting");
        for line in [
            r#"{"id":"m1","type":"user","content":"hel"#,
            r#"{"id":"m1","type":["user"],"content":"hello"}"#,
        ] {
            saved.file(titled(line));
            assert_eq!(saved.only().title(), "Greeting");
        }
        let hello = message("m1", "user", "\"hello\"");
        saved.file(format!("no json\n\n{}{hello}{{\"$set\":", started(ID)));
        assert_eq!(saved.only().title(), "hello");
        saved.file(started(ID) + "\n\n");
        assert_eq!(saved.list(), [], "blank lines aren't broken ones");
    }

    /// As Gemini CLI saved it before it had one record a line.
    const OLDER: &str = r#"{
  "sessionId": "0a000000-0000-4000-8000-000000000001",
  "projectHash": "00",
  "startTime": "2026-03-01T10:00:00.000Z",
  "lastUpdated": "2026-03-01T10:00:20.500Z",
  "messages": [
    { "id": "m1", "type": "user", "content": "the first prompt" },
    { "id": "m2", "type": "gemini", "content": "Hi." }
  ]
}"#;

    #[test]
    fn an_older_file_in_one_piece_is_listed_when_it_is_short() {
        let saved = Saved::new();
        let older = "tmp/shop/chats/session-2026-03-01T10-00-0a000000.json";
        saved.write(older, OLDER);
        let session = saved.only();
        assert_eq!((session.id.as_str(), session.used), (ID, 1_772_359_220));
        assert_eq!(session.title(), "the first prompt");
        // Its start and end alone can't be understood.
        saved.write(older, OLDER.replace("Hi.", &"x".repeat(200_000)));
        assert_eq!(saved.list(), []);
    }

    #[test]
    fn a_copy_gemini_left_behind_is_not_listed_twice() {
        let saved = Saved::new();
        saved.write("tmp/shop/.project_root", "/code/shop");
        // What it was before it was resumed, and where it was before projects had names.
        let older = OLDER.replace("the first prompt", "the older file");
        saved.write(
            "tmp/shop/chats/session-2026-03-01T10-00-0a000000.json",
            &older,
        );
        saved.write(
            "tmp/2f1a/chats/session-2026-03-01T10-00-0a000000.json",
            &older,
        );
        let hello = message("m1", "user", "\"hello\"");
        saved.file(started(ID) + &hello + &change("lastUpdated", "2026-03-02T10:00:00.000Z"));
        let session = saved.only();
        assert_eq!(session.title(), "hello");
        assert_eq!(session.dir, Some("/code/shop".into()));

        // An id the user chose can be in two projects. Those are two.
        saved.write("tmp/docs/.project_root", "/code/docs");
        saved.write("tmp/docs/chats/session-1.jsonl", started(ID) + &hello);
        assert_eq!(saved.list().len(), 2);
    }

    #[test]
    fn one_is_resumed_by_its_whole_id_and_never_by_a_place_in_the_list() {
        let saved = Saved::new();
        saved.file(TITLED);
        let args = |id: &str| {
            let session = SavedSession {
                id: id.to_owned(),
                dir: Some(saved.0.path().to_owned()),
                ..saved.only()
            };
            let plan = resume_plan(&session, |adapter| Some(adapter.binary_name().into()));
            plan.map(|plan| (plan.program, plan.args))
        };
        let (program, resume) = args(ID).unwrap();
        assert_eq!(program, PathBuf::from("gemini"));
        assert_eq!(resume, ["--resume", ID]);
        assert!(args("my-session_2").is_ok());
        // Ids that `gemini --session-id` takes, but `--resume` could take for another session.
        for id in ["latest", "2", "20260301"] {
            let err = args(id).unwrap_err().to_string();
            assert!(
                err.contains("can't resume this saved session of Gemini CLI"),
                "{err}"
            );
        }
    }
}
