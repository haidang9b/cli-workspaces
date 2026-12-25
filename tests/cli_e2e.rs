//! End to end: run the real `cliws` binary the way a person does in a
//! terminal, and check what it prints, its exit code and what it saved.
//!
//! No AI CLI is needed: tests that start one put a stub called `claude` on
//! PATH. Config and data stay in a temp dir (`CLIWS_HOME`).

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::mpsc;
use std::time::{Duration, Instant, SystemTime};

use cli_workspaces::pty::{Event, Session, Size, SpawnSpec};

struct Home {
    tmp: tempfile::TempDir,
}

impl Home {
    fn new() -> Self {
        let home = Self {
            tmp: tempfile::tempdir().unwrap(),
        };
        for dir in ["bin", "projects/api", "projects/docs"] {
            std::fs::create_dir_all(home.path(dir)).unwrap();
        }
        home
    }

    fn path(&self, relative: &str) -> PathBuf {
        self.tmp.path().join(relative)
    }

    /// What every run gets. PATH isn't in it.
    fn env(&self) -> Vec<(String, OsString)> {
        let env = |name: &str, value: OsString| (name.to_owned(), value);
        vec![
            env("CLIWS_HOME", self.path("cliws-home").into()),
            env("CLIWS_LOG", "debug".into()),
            // On Windows the home dir can't be moved, but the CLIs' own ones can:
            // no test sees the user's own sessions.
            env("CLAUDE_CONFIG_DIR", self.path("claude").into()),
            env("COPILOT_HOME", self.path("copilot").into()),
            env("GEMINI_CLI_HOME", self.path("gemini").into()),
            env("CODEX_HOME", self.path("codex").into()),
        ]
    }

    /// Our stubs come first; the rest of PATH is still needed for git.
    fn search_path(&self) -> OsString {
        let mut search = vec![self.path("bin")];
        search.extend(std::env::split_paths(
            &std::env::var_os("PATH").unwrap_or_default(),
        ));
        std::env::join_paths(search).unwrap()
    }

    /// Run `cliws <args>` in `projects/`.
    fn cliws(&self, args: &[&str]) -> Ran {
        self.cliws_with("PATH", self.search_path(), args)
    }

    /// The same with another PATH.
    fn cliws_finding(&self, search_path: OsString, args: &[&str]) -> Ran {
        self.cliws_with("PATH", search_path, args)
    }

    /// The same with another value for one variable.
    fn cliws_with(&self, name: &str, value: OsString, args: &[&str]) -> Ran {
        let output = Command::new(env!("CARGO_BIN_EXE_cliws"))
            .args(args)
            .current_dir(self.path("projects"))
            .envs(self.env())
            .env("PATH", self.search_path())
            .env(name, value)
            .output()
            .expect("start cliws");
        Ran::new(args, output)
    }

    /// The same in a terminal: wait for `question`, type `answer` and Enter.
    /// `out` is what the screen shows at the end.
    fn cliws_answering(&self, args: &[&str], question: &str, answer: &str) -> Ran {
        const TIMEOUT: Duration = Duration::from_secs(30);
        let mut env = self.env();
        env.push(("PATH".to_owned(), self.search_path()));
        let spec = SpawnSpec {
            program: env!("CARGO_BIN_EXE_cliws").into(),
            args: args.iter().map(OsString::from).collect(),
            cwd: self.path("projects"),
            env,
        };
        let (tx, rx) = mpsc::channel();
        let mut session = Session::spawn(&spec, Size::new(30, 200), None, move |event| {
            let _ = tx.send(event);
        })
        .expect("start cliws in a terminal");
        let deadline = Instant::now() + TIMEOUT;
        let mut answered = false;
        let mut code = None;
        // Once it's gone, until it has been quiet for a moment.
        loop {
            match rx.recv_timeout(Duration::from_millis(300)) {
                Ok(Event::Output(bytes)) => session.feed(&bytes),
                Ok(Event::Closed) | Err(_) if code.is_some() => break,
                _ => {}
            }
            let screen = session.screen().contents();
            if !answered && screen.contains(question) {
                assert!(
                    !screen.contains("args="),
                    "started before the answer:\n{screen}"
                );
                session.send(format!("{answer}\r").into_bytes());
                answered = true;
            }
            code = code.or_else(|| session.try_wait());
            assert!(Instant::now() < deadline, "timed out; screen:\n{screen}");
        }
        let screen = session.screen().contents();
        assert!(answered, "never asked {question:?}; screen:\n{screen}");
        Ran {
            what: format!("cliws {}, then {answer:?}", args.join(" ")),
            code: code.map(|code| code as i32),
            err: screen.clone(),
            out: screen,
        }
    }

    /// Put a program called `name` on PATH that prints its folder, some env vars
    /// and its arguments, then exits with 7.
    fn stub(&self, name: &str) {
        let (file, script) = if cfg!(windows) {
            (
                format!("{name}.cmd"),
                "@echo off\r\necho cwd=%CD%\r\necho greeting=%GREETING%\r\necho config=%CLAUDE_CONFIG_DIR%\r\necho home=%GEMINI_CLI_HOME%\r\necho copilot=%COPILOT_HOME%\r\necho args=%*\r\nexit /b 7\r\n",
            )
        } else {
            (
                name.to_owned(),
                "#!/bin/sh\necho \"cwd=$PWD\"\necho \"greeting=$GREETING\"\necho \"config=$CLAUDE_CONFIG_DIR\"\necho \"home=$GEMINI_CLI_HOME\"\necho \"copilot=$COPILOT_HOME\"\necho \"args=$*\"\nexit 7\n",
            )
        };
        let path = self.path("bin").join(file);
        std::fs::write(&path, script).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
    }

    /// A conversation as Claude Code saves it, about `prompt`, in `projects/<dir>`.
    fn saved_session(&self, id: &str, dir: &str, prompt: &str, title: &str, day: u32) -> PathBuf {
        self.saved_session_in("claude", id, dir, prompt, title, day)
    }

    /// The same in another config directory.
    fn saved_session_in(
        &self,
        config_dir: &str,
        id: &str,
        dir: &str,
        prompt: &str,
        title: &str,
        day: u32,
    ) -> PathBuf {
        let project = self.path(config_dir).join("projects").join(dir);
        std::fs::create_dir_all(&project).unwrap();
        let cwd = self.path("projects").join(dir);
        let lines = [
            serde_json::json!({
                "type": "user", "entrypoint": "cli", "cwd": cwd, "sessionId": id,
                "timestamp": format!("2026-03-{day:02}T10:00:00.000Z"),
                "message": { "role": "user", "content": prompt },
            }),
            serde_json::json!({ "type": "ai-title", "aiTitle": title, "sessionId": id }),
        ];
        let file = project.join(format!("{id}.jsonl"));
        std::fs::write(&file, lines.map(|line| line.to_string() + "\n").concat()).unwrap();
        file
    }

    /// The same as Gemini CLI saves it, in its own directory for `projects/<dir>`.
    fn saved_by_gemini(&self, id: &str, dir: &str, prompt: &str, day: u32) -> PathBuf {
        let project = self.path("gemini/.gemini/tmp").join(dir);
        std::fs::create_dir_all(project.join("chats")).unwrap();
        let root = self.path("projects").join(dir).display().to_string();
        let root = if cfg!(windows) {
            root.to_lowercase()
        } else {
            root
        };
        std::fs::write(project.join(".project_root"), root).unwrap();
        let at = format!("2026-03-{day:02}T10:00:00.000Z");
        let lines = [
            serde_json::json!({
                "sessionId": id, "projectHash": "00", "startTime": at, "lastUpdated": at, "kind": "main",
            }),
            serde_json::json!({
                "id": "m1", "timestamp": at, "type": "user", "content": [{ "text": prompt }],
            }),
            serde_json::json!({ "$set": { "lastUpdated": at } }),
        ];
        let short: String = id.chars().take(8).collect();
        let name = format!("session-2026-03-{day:02}T10-00-{short}.jsonl");
        let file = project.join("chats").join(name);
        std::fs::write(&file, lines.map(|line| line.to_string() + "\n").concat()).unwrap();
        file
    }

    /// The same as Copilot saves it. It has no title of its own when `title` is empty.
    fn saved_by_copilot(
        &self,
        id: &str,
        dir: &str,
        prompt: &str,
        title: &str,
        day: u32,
    ) -> PathBuf {
        let session = self.path("copilot/session-state").join(id);
        std::fs::create_dir_all(&session).unwrap();
        let cwd = self.path("projects").join(dir);
        let at = format!("2026-03-{day:02}T10:00:00.000Z");
        let mut about = format!("id: {id}\ncwd: {}\n", cwd.display());
        if !title.is_empty() {
            about += &format!("name: {title}\n");
        }
        std::fs::write(session.join("workspace.yaml"), about).unwrap();
        let event = |kind: &str, data: serde_json::Value| serde_json::json!({ "type": kind, "data": data, "id": "e1", "timestamp": at, "parentId": null });
        let lines = [
            event(
                "session.start",
                serde_json::json!({ "sessionId": id, "startTime": at, "context": { "cwd": cwd } }),
            ),
            event("user.message", serde_json::json!({ "content": prompt })),
        ];
        let file = session.join("events.jsonl");
        std::fs::write(&file, lines.map(|line| line.to_string() + "\n").concat()).unwrap();
        file
    }

    fn config(&self) -> String {
        std::fs::read_to_string(self.path("cliws-home/config/config.toml")).unwrap_or_default()
    }

    /// Everything CLI Workspaces wrote: config, state and logs.
    fn everything_written(&self) -> String {
        fn read(dir: &Path, all: &mut String) {
            for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
                if entry.path().is_dir() {
                    read(&entry.path(), all);
                } else {
                    all.push_str(&String::from_utf8_lossy(
                        &std::fs::read(entry.path()).unwrap(),
                    ));
                }
            }
        }
        let mut all = String::new();
        read(&self.path("cliws-home"), &mut all);
        all
    }
}

struct Ran {
    what: String,
    code: Option<i32>,
    out: String,
    err: String,
}

impl Ran {
    fn new(args: &[&str], output: Output) -> Self {
        Self {
            what: format!("cliws {}", args.join(" ")),
            code: output.status.code(),
            out: String::from_utf8_lossy(&output.stdout).into_owned(),
            err: String::from_utf8_lossy(&output.stderr).into_owned(),
        }
    }

    #[track_caller]
    fn ok(self) -> Self {
        assert_eq!(self.code, Some(0), "{}\n{}", self.what, self.err);
        self
    }

    /// What the stub printed after `key`.
    #[track_caller]
    fn line(&self, key: &str) -> String {
        let line = self.out.lines().find_map(|line| line.strip_prefix(key));
        line.unwrap_or_else(|| panic!("no {key} in:\n{}\n{}", self.out, self.err))
            .trim()
            .to_owned()
    }

    #[track_caller]
    fn started_nothing(self) -> Self {
        for text in [&self.out, &self.err] {
            assert!(!text.contains("args="), "{} started it:\n{text}", self.what);
        }
        self
    }

    #[track_caller]
    fn refused(self, why: &str) -> Self {
        assert_eq!(self.code, Some(1), "{} should be refused", self.what);
        assert!(self.err.contains(why), "{}\n{}", self.what, self.err);
        self
    }
}

/// The same place, whatever the spelling (`/private/var`, 8.3 names, case).
#[track_caller]
fn assert_same_dir(printed: &str, expected: &Path) {
    let printed = Path::new(printed.trim());
    assert_eq!(
        printed.canonicalize().unwrap(),
        expected.canonicalize().unwrap()
    );
}

#[test]
fn a_workspace_from_saving_it_to_removing_it() {
    let home = Home::new();
    assert!(
        home.cliws(&["ws", "list"])
            .ok()
            .out
            .contains("No workspaces yet")
    );

    home.cliws(&["ws", "add", "api", "api", "--folder", "work/clients"])
        .ok();
    home.cliws(&["ws", "add", "docs", "docs"]).ok();
    let list = home.cliws(&["ws", "list"]).ok().out;
    for text in ["work", "clients", "api", "docs"] {
        assert!(list.contains(text), "{text} is missing from:\n{list}");
    }
    // With a folder given, only what's inside it.
    let work = home.cliws(&["ws", "list", "work"]).ok().out;
    assert!(work.contains("api") && !work.contains("docs"), "{work}");

    home.cliws(&["ws", "rename", "api", "backend"]).ok();
    assert_same_dir(
        &home.cliws(&["ws", "path", "backend"]).ok().out,
        &home.path("projects/api"),
    );
    home.cliws(&["ws", "path", "api"]).refused("api");

    home.cliws(&["ws", "rm", "backend"]).ok();
    let list = home.cliws(&["ws", "list"]).ok().out;
    assert!(!list.contains("backend"), "{list}");
    assert!(
        home.path("projects/api").is_dir(),
        "removing a workspace must leave its directory alone"
    );
}

#[test]
fn run_starts_the_real_program_with_the_profile_and_passes_its_exit_code() {
    let home = Home::new();
    home.stub("claude");
    home.cliws(&["ws", "add", "api", "api"]).ok();
    home.cliws(&[
        "profile",
        "add",
        "work",
        "--tool",
        "claude",
        "--env",
        "GREETING=hello",
        "--arg",
        "--verbose",
    ])
    .ok();

    let ran = home.cliws(&["run", "-p", "work", "-w", "api", "--", "--resume", "a b"]);
    assert_eq!(
        ran.code,
        Some(7),
        "the program's own exit code\n{}",
        ran.err
    );
    assert_same_dir(&ran.line("cwd="), &home.path("projects/api"));
    assert_eq!(ran.line("greeting="), "hello");
    // The profile's arguments first, then the user's. cmd keeps the quotes.
    assert_eq!(ran.line("args=").replace('"', ""), "--verbose --resume a b");
}

#[test]
fn a_secret_is_refused_and_written_nowhere() {
    let home = Home::new();
    let secret = "ghp_0123456789abcdefghijklmnopqrstuvwxyz";
    let env = format!("SETTING={secret}");
    let nameless = format!("={secret}");
    for args in [
        ["--env", env.as_str()],
        // The name forgotten: the message must not repeat what it got.
        ["--env", secret],
        ["--env", nameless.as_str()],
        ["--env", "ANTHROPIC_API_KEY=x"],
        ["--arg", "--api-key=x"],
    ] {
        let mut all = vec!["profile", "add", "work", "--tool", "claude"];
        all.extend(args);
        let ran = home.cliws(&all);
        assert_eq!(ran.code, Some(1), "{} should be refused", ran.what);
        assert!(
            !ran.err.contains(secret) && !ran.out.contains(secret),
            "the message shows the secret:\n{}",
            ran.err
        );
    }
    assert!(!home.config().contains("work"), "{}", home.config());
    assert!(!home.everything_written().contains(secret));
}

#[test]
fn saved_sessions_are_listed_and_narrowed_down() {
    let home = Home::new();
    assert!(
        home.cliws(&["history"])
            .ok()
            .out
            .contains("No saved sessions")
    );

    let ids = ["11111111-aaaa", "22222222-bbbb", "33333333-cccc"];
    let files = [
        home.saved_session(ids[0], "api", "the login fails", "Fix the login", 1),
        home.saved_session(
            ids[1],
            "docs",
            "translate the login page",
            "Trang Đà Nẵng",
            3,
        ),
        home.saved_session(ids[2], "api", "speed it up", "Faster start", 2),
    ];
    // A file cut off in the middle of a line, and one that can't be read at all.
    let half = "{\"type\":\"user\",\"message\":{\"content\":\"half a sec";
    let text = std::fs::read_to_string(&files[2]).unwrap();
    std::fs::write(&files[2], format!("not json either\n{text}{half}")).unwrap();
    std::fs::create_dir(files[0].with_file_name("unreadable.jsonl")).unwrap();
    std::fs::write(home.path("claude/projects/stray.txt"), "a stray login").unwrap();
    // One is still being written to, as by a CLI that runs.
    let _running = std::fs::File::options()
        .append(true)
        .open(&files[0])
        .unwrap();
    let there = everything_in(&home.path("claude"));
    let before = files.each_ref().map(|file| {
        let modified = file.metadata().unwrap().modified().unwrap();
        (std::fs::read(file).unwrap(), modified)
    });

    let list = home.cliws(&["history"]).ok().out;
    let lines: Vec<&str> = list.lines().collect();
    for (line, wanted) in lines.iter().zip([
        ["claude", "22222222", "Trang Đà Nẵng", "docs"],
        ["claude", "33333333", "Faster start", "api"],
        ["claude", "11111111", "Fix the login", "api"],
    ]) {
        for text in wanted {
            assert!(
                line.contains(text),
                "{text} is missing from {line:?} in:\n{list}"
            );
        }
    }
    assert!(list.trim_end().ends_with("3 saved sessions."), "{list}");

    // Words of the title, the first prompt or the directory, in any order.
    let titles = |args: &[&str]| {
        let mut all = vec!["history", "--json"];
        all.extend(args);
        let out = home.cliws(&all).ok().out;
        let listing: serde_json::Value = serde_json::from_str(&out).unwrap();
        let sessions = listing["saved_sessions"].as_array().unwrap().clone();
        let titles: Vec<String> = sessions
            .iter()
            .map(|session| session["title"].as_str().unwrap().to_owned())
            .collect();
        (listing["total"].as_u64().unwrap(), titles)
    };
    let out = home.cliws(&["history", "--json", "nang"]).ok().out;
    let listing: serde_json::Value = serde_json::from_str(&out).unwrap();
    let expected = serde_json::json!({
        "total": 1,
        "saved_sessions": [{
            "tool": "claude",
            "id": "22222222-bbbb",
            "title": "Trang Đà Nẵng",
            "dir": home.path("projects").join("docs"),
            "used": 1_772_532_000,
            "profiles": [],
        }],
    });
    assert_eq!(listing, expected);
    let (login, danang) = ("Fix the login".to_owned(), "Trang Đà Nẵng".to_owned());
    assert_eq!(titles(&["LOGIN"]), (2, vec![danang.clone(), login.clone()]));
    assert_eq!(titles(&["da", "nang"]), (1, vec![danang.clone()]));
    assert_eq!(titles(&["login", "--project", "api"]), (1, vec![login]));
    assert_eq!(
        titles(&["--limit", "1", "--tool", "claude"]),
        (3, vec![danang])
    );
    assert_eq!(titles(&["nothing like it"]), (0, vec![]));
    let one = home.cliws(&["history", "--limit", "1"]).ok().out;
    assert!(one.contains("1 of 3 saved sessions"), "{one}");
    home.cliws(&["history", "--tool", "codex"])
        .refused("can't list the saved sessions of Codex CLI yet");

    // Claude Code's files are as they were, and what they say is in none of ours.
    for (file, (bytes, modified)) in files.iter().zip(&before) {
        assert_eq!(&std::fs::read(file).unwrap(), bytes);
        assert_eq!(&file.metadata().unwrap().modified().unwrap(), modified);
    }
    assert_eq!(everything_in(&home.path("claude")), there);
    let written = home.everything_written();
    for skipped in ["unreadable.jsonl", "33333333-cccc.jsonl", "stray.txt"] {
        assert!(written.contains(skipped), "no {skipped} in:\n{written}");
    }
    assert!(
        !written.contains("22222222-bbbb"),
        "nothing was wrong with it"
    );
    for text in ["login", "Faster", "speed it up", "half a sec", "not json"] {
        assert!(
            !written.contains(text),
            "{text:?} is in our files:\n{written}"
        );
    }
}

#[test]
fn the_newest_20_saved_sessions_are_shown() {
    let home = Home::new();
    for day in 1..=21 {
        home.saved_session(&format!("{day:08}"), "api", "hello", "Greeting", day);
    }
    let list = home.cliws(&["history"]).ok().out;
    assert!(list.starts_with("claude  00000021  "), "{list}");
    assert!(
        list.contains("00000002") && !list.contains("00000001"),
        "{list}"
    );
    assert!(list.contains("20 of 21 saved sessions"), "{list}");
}

/// As if `file` was last written to `seconds` ago.
fn written_ago(file: &Path, seconds: u64) {
    let file = std::fs::File::options().write(true).open(file).unwrap();
    file.set_modified(SystemTime::now() - Duration::from_secs(seconds))
        .unwrap();
}

#[test]
fn a_saved_session_is_resumed_in_its_directory_by_the_start_of_its_id() {
    let home = Home::new();
    home.stub("claude");
    for (id, dir, title) in [
        ("3f2a1111-aaaa", "api", "Fix the login"),
        ("3f2a1111-bbbb", "docs", "Write the guide"),
        ("7d1f0c52-cccc", "docs", "Trang Đà Nẵng"),
        ("--version", "api", "Not an id"),
    ] {
        let file = home.saved_session(id, dir, "hello there", title, 1);
        written_ago(&file, 61);
    }
    let there = everything_in(&home.path("claude"));

    let ran = home.cliws(&["resume", "7d1f"]);
    assert_eq!(
        ran.code,
        Some(7),
        "the program's own exit code\n{}",
        ran.err
    );
    assert_same_dir(&ran.line("cwd="), &home.path("projects/docs"));
    assert_eq!(ran.line("args="), "--resume 7d1f0c52-cccc");
    let ran = home.cliws(&["resume", "3f2a1111-aaaa"]);
    assert_eq!(ran.line("args="), "--resume 3f2a1111-aaaa");
    assert_same_dir(&ran.line("cwd="), &home.path("projects/api"));

    // Several: which ones, with ids long enough to tell them apart.
    let ran = home
        .cliws(&["resume", "3f2a"])
        .refused("2 saved sessions have an id that starts with \"3f2a\"")
        .started_nothing();
    for text in ["3f2a1111-aaaa", "Fix the login", "3f2a1111-bbbb", "docs"] {
        assert!(ran.err.contains(text), "no {text} in:\n{}", ran.err);
    }
    assert!(!ran.err.contains("7d1f"), "{}", ran.err);

    // Only what's in the list, and never as an option.
    for id in ["9", "aaaa", ""] {
        home.cliws(&["resume", id])
            .refused("no saved session has an id that starts with")
            .started_nothing();
    }
    home.cliws(&["resume", "--", "--version"])
        .refused("can't resume a saved session with the id \"--version\"")
        .started_nothing();

    // What it needs is gone.
    let only_stubs = home.path("bin").into_os_string();
    std::fs::remove_dir_all(home.path("projects/docs")).unwrap();
    home.cliws(&["resume", "7d1f"])
        .refused(&home.path("projects").join("docs").display().to_string())
        .started_nothing();
    std::fs::remove_dir_all(home.path("bin")).unwrap();
    home.cliws_finding(only_stubs, &["resume", "3f2a1111-a"])
        .refused("claude isn't installed");

    assert_eq!(everything_in(&home.path("claude")), there);
    let written = home.everything_written();
    for text in ["login", "guide", "Nẵng", "hello there"] {
        assert!(
            !written.contains(text),
            "{text:?} is in our files:\n{written}"
        );
    }
}

#[test]
fn a_saved_session_that_may_still_be_running_is_asked_about_first() {
    let home = Home::new();
    home.stub("claude");
    let file = home.saved_session("3f2a1111-aaaa", "api", "hello", "Fix the login", 1);
    let just_now = || written_ago(&file, 5);

    just_now();
    home.cliws(&["resume", "3f2a"])
        .refused("may still be running")
        .started_nothing();

    let question = "Resume it anyway? [y/N]";
    just_now();
    let ran = home.cliws_answering(&["resume", "3f2a"], question, "");
    assert!(ran.out.contains("Fix the login"), "{}", ran.out);
    ran.refused("nothing was started").started_nothing();

    just_now();
    let ran = home.cliws_answering(&["resume", "3f2a"], question, "y");
    assert_eq!(ran.code, Some(7), "{}", ran.out);
    assert_eq!(ran.line("args="), "--resume 3f2a1111-aaaa");
}

#[test]
fn a_saved_session_of_a_profile_is_listed_and_resumed_with_it() {
    let home = Home::new();
    home.stub("claude");
    let (work, side) = (home.path("claude-work"), home.path("claude-side"));
    let side_env = format!("CLAUDE_CONFIG_DIR={}", side.display());
    let add = |name: &str, how: &[&str]| {
        let mut all = vec!["profile", "add", name, "--tool", "claude"];
        all.extend(how);
        home.cliws(&all).ok();
    };
    let work_dir = work.to_str().unwrap();
    add("work", &["--config-dir", work_dir, "--arg", "--verbose"]);
    add("side", &["--env", &side_env]);
    for (config_dir, id, dir, title, day) in [
        ("claude", "11111111-aaaa", "docs", "Write the guide", 1),
        ("claude-work", "22222222-bbbb", "api", "Fix the login", 2),
        ("claude-side", "33333333-cccc", "docs", "Faster start", 3),
    ] {
        let file = home.saved_session_in(config_dir, id, dir, "hello there", title, day);
        written_ago(&file, 61);
        std::fs::write(home.path(config_dir).join(".credentials.json"), "sesame").unwrap();
    }

    let list = home.cliws(&["history"]).ok().out;
    let lines: Vec<&str> = list.lines().collect();
    assert!(lines[0].starts_with("claude:side  33333333  "), "{list}");
    assert!(lines[1].starts_with("claude:work  22222222  "), "{list}");
    assert!(
        lines[2].starts_with("claude       11111111  "),
        "found without a profile:\n{list}"
    );
    assert!(list.ends_with("\n3 saved sessions.\n"), "{list}");
    let profiles = |home: &Home| {
        let out = home.cliws(&["history", "--json"]).ok().out;
        let listing: serde_json::Value = serde_json::from_str(&out).unwrap();
        let sessions = listing["saved_sessions"].as_array().unwrap().clone();
        let profiles: Vec<_> = sessions.iter().map(|s| s["profiles"].clone()).collect();
        serde_json::Value::from(profiles)
    };
    assert_eq!(profiles(&home), serde_json::json!([["side"], ["work"], []]));

    let ran = home.cliws(&["resume", "2222"]);
    assert_eq!(ran.code, Some(7), "{}", ran.err);
    assert_same_dir(&ran.line("config="), &work);
    assert_same_dir(&ran.line("cwd="), &home.path("projects/api"));
    assert_eq!(ran.line("args="), "--verbose --resume 22222222-bbbb");
    let ran = home.cliws(&["resume", "3333"]);
    assert_same_dir(&ran.line("config="), &side);
    assert_eq!(ran.line("args="), "--resume 33333333-cccc");
    let ran = home.cliws(&["resume", "1111"]);
    assert_same_dir(&ran.line("config="), &home.path("claude"));
    assert_eq!(ran.line("args="), "--resume 11111111-aaaa");
    // Given as a relative path, it would be another one in the session's directory.
    let ran = home.cliws_with("CLAUDE_CONFIG_DIR", "../claude".into(), &["resume", "1111"]);
    assert_same_dir(&ran.line("config="), &home.path("claude"));

    // Two profiles in one place: listed once, and which one is the user's choice.
    add("boss", &["--config-dir", work_dir]);
    let list = home.cliws(&["history", "login"]).ok().out;
    assert!(
        list.starts_with("claude:boss, claude:work  22222222  "),
        "{list}"
    );
    assert!(list.ends_with("\n1 saved session.\n"), "{list}");
    assert_eq!(
        profiles(&home),
        serde_json::json!([["side"], ["boss", "work"], []])
    );
    let ran = home.cliws(&["resume", "2222"]).started_nothing();
    for name in ["boss", "work"] {
        let command = format!("cliws run claude -p {name} -- --resume 22222222-bbbb");
        assert!(ran.err.contains(&command), "no {command} in:\n{}", ran.err);
        let by_hand: Vec<&str> = command.split(' ').skip(1).collect();
        assert_same_dir(&home.cliws(&by_hand).line("config="), &work);
    }
    ran.refused("CLI Workspaces doesn't choose");

    // The value of a profile's variable and the logins are in no log.
    let mut logs = String::new();
    for file in everything_in(&home.path("cliws-home/data/logs")) {
        logs += &std::fs::read_to_string(file).unwrap();
    }
    assert!(logs.contains("launching"), "{logs}");
    for text in ["claude-side", "sesame", "hello there", "login"] {
        assert!(!logs.contains(text), "{text:?} is in the log:\n{logs}");
    }

    // Without the profiles some would be missing, so it says why instead.
    let config = home.path("cliws-home/config/config.toml");
    std::fs::write(&config, "[profiles.work\n").unwrap();
    for args in [&["history"][..], &["resume", "1111"]] {
        home.cliws(args).refused("config.toml").started_nothing();
    }
}

#[test]
fn a_session_gemini_saved_with_a_profile_is_listed_and_resumed_with_it() {
    let home = Home::new();
    home.stub("gemini");
    written_ago(
        &home.saved_by_gemini("5a10c3d2-aaaa", "api", "hello", 1),
        61,
    );
    let work = home.path("gemini-work");
    std::fs::rename(home.path("gemini"), &work).unwrap();
    written_ago(
        &home.saved_by_gemini("9b04e7f6-cccc", "docs", "hello", 2),
        61,
    );
    let env = format!("GEMINI_CLI_HOME={}", work.display());
    home.cliws(&["profile", "add", "work", "--tool", "gemini", "--env", &env])
        .ok();

    let list = home.cliws(&["history"]).ok().out;
    let lines: Vec<&str> = list.lines().collect();
    assert!(lines[0].starts_with("gemini       9b04e7f6  "), "{list}");
    assert!(lines[1].starts_with("gemini:work  5a10c3d2  "), "{list}");

    let ran = home.cliws(&["resume", "5a10"]);
    assert_same_dir(&ran.line("home="), &work);
    assert_eq!(ran.line("args="), "--resume 5a10c3d2-aaaa");
    // Given as a relative path, it would be another one in the session's directory.
    let ran = home.cliws_with("GEMINI_CLI_HOME", "../gemini".into(), &["resume", "9b04"]);
    assert_same_dir(&ran.line("home="), &home.path("gemini"));
}

#[test]
fn a_session_gemini_saved_is_listed_with_the_others_and_resumed_by_its_id() {
    let home = Home::new();
    home.stub("gemini");
    let api = home.saved_by_gemini("5a10c3d2-aaaa", "api", "the login fails\nhelp", 1);
    home.saved_session("7d1f0c52-bbbb", "api", "hello", "Fix the start page", 2);
    home.saved_by_gemini("9b04e7f6-cccc", "docs", "translate the guide", 3);
    // Of a directory Gemini has forgotten.
    let lost = home.saved_by_gemini("c0de0000-dddd", "old", "tidy up", 4);
    std::fs::remove_file(home.path("gemini/.gemini/tmp/old/.project_root")).unwrap();
    let half = std::fs::read_to_string(&lost).unwrap() + "{\"id\":\"m2\",\"content\":\"half a sec";
    std::fs::write(&lost, half).unwrap();
    written_ago(&api, 61);
    written_ago(&lost, 61);
    let before = std::fs::read(&api).unwrap();

    let list = home.cliws(&["history"]).ok().out;
    let lines: Vec<&str> = list.lines().collect();
    for (line, wanted) in lines.iter().zip([
        ["gemini", "c0de0000", "tidy up"],
        ["gemini", "9b04e7f6", "translate the guide"],
        ["claude", "7d1f0c52", "Fix the start page"],
        ["gemini", "5a10c3d2", "the login fails"],
    ]) {
        for text in wanted {
            assert!(
                line.contains(text),
                "{text} is missing from {line:?} in:\n{list}"
            );
        }
    }
    let api_dir = home.path("projects").join("api").display().to_string();
    let in_api = lines[3].to_lowercase();
    assert!(in_api.ends_with(&api_dir.to_lowercase()), "{list}");
    let list = home
        .cliws(&["history", "--tool", "gemini", "--project", "api"])
        .ok()
        .out;
    assert!(
        list.contains("5a10c3d2") && list.contains("1 saved session."),
        "{list}"
    );

    // Its place in Gemini's own list has changed since it was picked; its id hasn't.
    home.saved_by_gemini("ffff0000-eeee", "api", "a newer one", 5);
    let there = everything_in(&home.path("gemini"));
    let ran = home.cliws(&["resume", "5a10"]);
    assert_eq!(ran.code, Some(7), "{}", ran.err);
    assert_eq!(ran.line("args="), "--resume 5a10c3d2-aaaa");
    assert_same_dir(&ran.line("cwd="), &home.path("projects/api"));

    home.cliws(&["resume", "c0de"])
        .refused("Gemini CLI's file doesn't say which folder on disk")
        .started_nothing();

    assert_eq!(std::fs::read(&api).unwrap(), before);
    assert_eq!(everything_in(&home.path("gemini")), there);
    let written = home.everything_written();
    assert!(written.contains("-c0de0000.jsonl"), "{written}");
    for text in ["login", "translate", "tidy up", "a newer one", "half a sec"] {
        assert!(
            !written.contains(text),
            "{text:?} is in our files:\n{written}"
        );
    }
}

/// Keep everyone else from opening `file` until the result is dropped.
fn closed_to_others(file: &Path) -> std::fs::File {
    let mut options = std::fs::File::options();
    #[cfg(windows)]
    std::os::windows::fs::OpenOptionsExt::share_mode(&mut options, 0);
    let held = options.read(true).open(file).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        held.set_permissions(std::fs::Permissions::from_mode(0))
            .unwrap();
    }
    assert!(std::fs::File::open(file).is_err(), "it can still be opened");
    held
}

#[test]
fn sessions_copilot_saved_are_listed_and_never_looked_for_in_its_database() {
    let home = Home::new();
    let api = home.saved_by_copilot("0c10c3d2-aaaa", "api", "the login fails\nhelp", "", 1);
    home.saved_session("7d1f0c52-bbbb", "api", "hello", "Fix the start page", 2);
    let guide = "Translate the guide";
    let docs = home.saved_by_copilot("9b04e7f6-cccc", "docs", "translate it", guide, 3);
    let unreadable = home.saved_by_copilot("dddd0000-dddd", "docs", "in use", "", 4);
    // Opened once, and nothing said.
    let lock = home.path("copilot/session-state/eeee0000-eeee/session.lock");
    std::fs::create_dir_all(lock.parent().unwrap()).unwrap();
    std::fs::write(&lock, "").unwrap();
    // Its databases, with something in them that would be listed.
    let databases = [
        home.path("copilot/session-store.db"),
        home.path("copilot/session-state/0c10c3d2-aaaa/session.db"),
    ];
    for database in &databases {
        std::fs::copy(&api, database).unwrap();
    }
    let _held: Vec<_> = databases
        .iter()
        .chain([&unreadable])
        .map(|file| closed_to_others(file))
        .collect();
    let there = everything_in(&home.path("copilot"));
    let before = [&api, &docs].map(|file| {
        let modified = file.metadata().unwrap().modified().unwrap();
        (std::fs::read(file).unwrap(), modified)
    });

    let list = home.cliws(&["history"]).ok().out;
    let lines: Vec<&str> = list.lines().collect();
    for (line, wanted) in lines.iter().zip([
        ["copilot", "9b04e7f6", guide, "docs"],
        ["claude", "7d1f0c52", "Fix the start page", "api"],
        ["copilot", "0c10c3d2", "the login fails", "api"],
    ]) {
        for text in wanted {
            assert!(
                line.contains(text),
                "{text} is missing from {line:?} in:\n{list}"
            );
        }
    }
    assert!(list.trim_end().ends_with("3 saved sessions."), "{list}");
    let out = home
        .cliws(&["history", "--tool", "copilot", "--project", "api", "--json"])
        .ok()
        .out;
    let listing: serde_json::Value = serde_json::from_str(&out).unwrap();
    let expected = serde_json::json!({
        "total": 1,
        "saved_sessions": [{
            "tool": "copilot",
            "id": "0c10c3d2-aaaa",
            "title": "the login fails",
            "dir": home.path("projects").join("api"),
            "used": 1_772_359_200,
            "profiles": [],
        }],
    });
    assert_eq!(listing, expected);

    for (file, (bytes, modified)) in [&api, &docs].iter().zip(&before) {
        assert_eq!(&std::fs::read(file).unwrap(), bytes);
        assert_eq!(&file.metadata().unwrap().modified().unwrap(), modified);
    }
    assert_eq!(everything_in(&home.path("copilot")), there);
    // A file that couldn't be opened is in the log. No database is, so none was tried.
    let written = home.everything_written();
    assert!(written.contains("dddd0000-dddd"), "{written}");
    for text in [".db", "eeee0000", "login", "guide", "in use"] {
        assert!(
            !written.contains(text),
            "{text:?} is in our files:\n{written}"
        );
    }
}

#[test]
fn a_session_copilot_saved_with_a_profile_shows_it_and_resuming_starts_nothing_yet() {
    let home = Home::new();
    let work = home.path("copilot-work");
    let side = home.path("copilot-side");
    for (id, dir) in [
        ("0c10c3d2-aaaa", Some(&work)),
        ("5a10c3d2-bbbb", Some(&side)),
        ("9b04e7f6-cccc", None),
    ] {
        let file = home.saved_by_copilot(id, "api", "the login fails", "", 1);
        written_ago(&file, 61);
        if let Some(dir) = dir {
            std::fs::rename(home.path("copilot"), dir).unwrap();
        }
    }
    // Two profiles that look like two accounts could have the same login.
    let own = ["profile", "add", "own", "--tool", "copilot", "--config-dir"];
    home.cliws(&[&own[..], &[&work.display().to_string()]].concat())
        .refused("isn't known to give copilot its own login");
    for (name, dir) in [("work", &work), ("side", &side)] {
        let env = format!("COPILOT_HOME={}", dir.display());
        home.cliws(&["profile", "add", name, "--tool", "copilot", "--env", &env])
            .ok();
    }
    let list = home.cliws(&["history"]).ok().out;
    for line in [
        "copilot:work  0c10c3d2  ",
        "copilot:side  5a10c3d2  ",
        "copilot       9b04e7f6  ",
    ] {
        assert!(list.contains(line), "no {line:?} in:\n{list}");
    }

    // The CLI gets the same directory it is listed from.
    home.stub("copilot");
    let ran = home.cliws(&["run", "-p", "work"]);
    assert_same_dir(&ran.line("copilot="), &work);

    // Whether it would find the session again isn't known, installed or not.
    let only_ours = home.path("bin").into_os_string();
    let why = "can't resume the saved sessions of GitHub Copilot CLI yet";
    for id in ["9b04", "0c10", "5a10c3d2-bbbb"] {
        home.cliws(&["resume", id]).refused(why).started_nothing();
    }
    std::fs::remove_dir_all(home.path("bin")).unwrap();
    home.cliws_finding(only_ours, &["resume", "9b04"])
        .refused(why);
}

/// The paths of all there is in a directory.
fn everything_in(dir: &Path) -> Vec<PathBuf> {
    let mut all = Vec::new();
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        all.push(entry.path());
        all.extend(everything_in(&entry.path()));
    }
    all.sort();
    all
}

#[test]
fn a_command_from_saving_it_to_removing_it() {
    let home = Home::new();
    home.cliws(&["ws", "add", "api", "api"]).ok();
    let without = home.config();

    home.cliws(&[
        "ws",
        "set",
        "api",
        "--command",
        "dev=npm run dev -- --port=80",
        "--command",
        r#"check=npm test && echo "all good""#,
    ])
    .ok();
    let shown = home.cliws(&["ws", "show", "api"]).ok().out;
    let listed = "  commands   check  npm test && echo \"all good\"\n             \
                  dev    npm run dev -- --port=80\n";
    assert!(shown.contains(listed), "{shown}");

    // Refused: nothing is saved, and a secret is repeated nowhere.
    let saved = home.config();
    let secret = "ghp_0123456789abcdefghijklmnopqrstuvwxyz";
    let refuse = |command: &str, why: &str| {
        let ran = home
            .cliws(&["ws", "set", "api", "--command", command])
            .refused(why);
        for text in [&ran.out, &ran.err] {
            assert!(!text.contains(&secret[..5]), "it shows the secret:\n{text}");
        }
        assert_eq!(home.config(), saved);
    };
    refuse(&format!("up=deploy {secret}"), "looks like a key");
    refuse(&format!("up=deploy --api-key={secret}"), "looks like a key");
    refuse(&format!("API_KEY={secret} npm start"), "looks like a key");
    refuse(secret, "--command dev=\"npm run dev\"");
    refuse("go=claude -p \"go on\"", "cliws profile add");
    assert!(!home.everything_written().contains(secret));

    home.cliws(&["ws", "set", "api", "--no-command", "deploy"])
        .refused("has no command \"deploy\"");
    home.cliws(&[
        "ws",
        "set",
        "api",
        "--no-command",
        "dev",
        "--no-command",
        "check",
    ])
    .ok();
    let shown = home.cliws(&["ws", "show", "api"]).ok().out;
    assert!(!shown.contains("commands"), "{shown}");
    assert_eq!(home.config(), without);
}

#[test]
fn a_layout_with_a_command_from_saving_it_to_removing_it() {
    let home = Home::new();
    home.cliws(&["ws", "add", "api", "api"]).ok();
    let without = home.config();
    let set = |args: &[&str]| home.cliws(&[&["ws", "set", "api"], args].concat());

    // Every run would leave a file.
    set(&["--command", "dev=echo ran> ran.txt"]).ok();
    // The name alone isn't enough, and the message says how it's written.
    let ran = set(&["--layout", "columns", "--pane", "shell", "--pane", "dev"]);
    assert_eq!(ran.code, Some(2), "{}", ran.err);
    assert!(ran.err.contains("run:<command>"), "{}", ran.err);
    set(&[
        "--layout", "columns", "--pane", "shell", "--pane", "run:dve",
    ])
    .refused(r#"workspace "api", pane 2: no command named "dve""#);
    let set_up = set(&[
        "--layout", "columns", "--pane", "shell", "--pane", "run:dev",
    ])
    .ok();
    assert!(set_up.out.contains("shell, run:dev"), "{}", set_up.out);
    let shown = home.cliws(&["ws", "show", "api"]).ok().out;
    assert!(shown.contains("  panes      shell, run:dev\n"), "{shown}");

    set(&["--no-command", "dev"])
        .refused(r#"command "dev" can't be removed, because pane 2 of its layout runs it"#);
    // A terminal gets a plain shell, whatever the layout.
    home.cliws(&["ws", "open", "api", "--here"]).ok();
    assert!(
        !home.path("projects/api/ran.txt").exists(),
        "a command starts only when its layout is opened in the window"
    );

    set(&["--no-layout", "--no-command", "dev"]).ok();
    assert_eq!(home.config(), without);
}

#[test]
fn instructions_from_the_shared_file_to_claude_codes_own() {
    let home = Home::new();
    home.stub("claude");
    let text = |file: &Path| std::fs::read_to_string(file).unwrap();
    let own = "# Mine\r\n\r\nThe staging key is ghp_hunter2hunter2.\r\n";
    let claude_md = home.path("claude/CLAUDE.md");
    std::fs::create_dir_all(home.path("claude")).unwrap();
    std::fs::write(&claude_md, own).unwrap();
    std::fs::write(home.path("claude/.claude.json"), "{\"state\": 1}").unwrap();

    let ran = home.cliws(&["sync"]).ok();
    assert!(ran.out.contains("cliws sync --init"), "{}", ran.out);

    // Make the shared file. A second time leaves it as it is.
    let shared = home.path("cliws-home/config/shared/instructions.md");
    let ran = home.cliws(&["sync", "--init"]).ok();
    assert_same_dir(&ran.line("Made "), &shared);
    assert_eq!(text(&shared), "");
    std::fs::write(&shared, "Be brief.\nUse tabs.\n").unwrap();
    home.cliws(&["sync", "--init"]).ok();
    assert_eq!(text(&shared), "Be brief.\nUse tabs.\n");

    // Look first: nothing is written, and the user's own lines aren't shown.
    let ran = home.cliws(&["sync"]).ok().started_nothing();
    for part in [
        "Claude Code",
        "CLAUDE.md",
        "+ Use tabs.",
        "cliws sync --apply",
    ] {
        assert!(ran.out.contains(part), "no {part:?} in:\n{}", ran.out);
    }
    assert!(
        !ran.out.contains("Mine") && !ran.out.contains("ghp_"),
        "{}",
        ran.out
    );
    assert_eq!(text(&claude_md), own);
    assert!(!home.path("cliws-home/data/backups").exists());

    // Before anything is written: it's the file in here, not the real one.
    assert_same_dir(&ran.line("Claude Code: "), &claude_md);

    let ran = home.cliws(&["sync", "--apply"]).ok().started_nothing();
    assert_eq!(
        text(&claude_md),
        format!(
            "<!-- cliws:begin -->\r\nBe brief.\r\nUse tabs.\r\n<!-- cliws:end -->\r\n\r\n{own}"
        )
    );
    let backup = PathBuf::from(ran.line("Backup: "));
    assert_eq!(text(&backup.join("claude/CLAUDE.md")), own);

    // Nothing left to do.
    for args in [&["sync"][..], &["sync", "--apply"]] {
        let ran = home.cliws(args).ok();
        assert!(ran.out.contains("up to date"), "{}", ran.out);
    }
    let backups = || everything_in(&home.path("cliws-home/data/backups")).len();
    let before = backups();

    std::fs::write(&shared, "Be brief.\nUse spaces.\n").unwrap();
    let ran = home.cliws(&["sync"]).ok();
    assert!(ran.out.contains("- Use tabs.") && ran.out.contains("+ Use spaces."));
    assert!(!ran.out.contains("Be brief."), "{}", ran.out);
    home.cliws(&["sync", "--apply"]).ok();
    assert!(text(&claude_md).ends_with(own) && text(&claude_md).contains("Use spaces."));
    assert!(backups() > before);

    // A key in the shared file stops it.
    let now = text(&claude_md);
    std::fs::write(&shared, "Be brief.\nUse sk-ant-hunter2hunter2.\n").unwrap();
    for args in [&["sync"][..], &["sync", "--apply"]] {
        let ran = home.cliws(args).refused("instructions.md, line 2");
        assert!(!ran.err.contains("hunter2"), "{}", ran.err);
    }
    assert_eq!(text(&claude_md), now);
    assert_eq!(text(&home.path("claude/.claude.json")), "{\"state\": 1}");
}

#[test]
fn instructions_reach_every_installed_cli_and_a_broken_file_stays_as_it_is() {
    let home = Home::new();
    home.stub("gemini");
    home.stub("codex");
    // Only the stubs: which CLIs this computer has doesn't matter.
    let cliws = |args: &[&str]| home.cliws_finding(home.path("bin").into(), args);
    let text = |file: &str| std::fs::read_to_string(home.path(file)).unwrap();
    cliws(&["sync", "--init"]).ok();
    let shared = home.path("cliws-home/config/shared/instructions.md");
    std::fs::write(&shared, "Answer in haiku.\n").unwrap();
    let broken = "<!-- cliws:begin -->\nMy key is ghp_hunter2hunter2.\n";
    std::fs::create_dir_all(home.path("codex")).unwrap();
    std::fs::write(home.path("codex/AGENTS.md"), broken).unwrap();

    let ran = cliws(&["sync", "--apply"]).started_nothing();
    assert_eq!(ran.code, Some(1), "{}\n{}", ran.out, ran.err);
    for part in [
        "Claude Code: skipped",
        "GitHub Copilot CLI: skipped",
        "Gemini CLI: ",
        "Left as it is: ",
        "Written.",
    ] {
        assert!(ran.out.contains(part), "no {part:?} in:\n{}", ran.out);
    }
    assert!(!ran.out.contains("ghp_"), "{}", ran.out);
    assert!(text("gemini/.gemini/GEMINI.md").contains("Answer in haiku."));
    assert_eq!(text("codex/AGENTS.md"), broken);
    assert!(!home.path("claude").exists() && !home.path("copilot").exists());

    // By name, also without the CLI.
    cliws(&["sync", "--tool", "copilot", "--apply"]).ok();
    assert!(text("copilot/copilot-instructions.md").contains("Answer in haiku."));

    // Emptied: everything of ours goes.
    std::fs::write(&shared, "").unwrap();
    std::fs::write(home.path("codex/AGENTS.md"), "# Mine\n").unwrap();
    cliws(&["sync", "--apply"]).ok();
    assert_eq!(text("gemini/.gemini/GEMINI.md"), "");
    assert_eq!(text("codex/AGENTS.md"), "# Mine\n");

    // The log has numbers, not what was written or where.
    let logs = everything_in(&home.path("cliws-home/data/logs"));
    let log: String = logs
        .iter()
        .map(|file| std::fs::read_to_string(file).unwrap())
        .collect();
    assert!(log.contains("config sync"), "{log}");
    for part in ["haiku", "ghp_", "GEMINI.md", "AGENTS.md"] {
        assert!(!log.contains(part), "{part:?} in the log:\n{log}");
    }
}

#[test]
fn servers_from_the_shared_file_next_to_the_users_own_in_geminis_settings() {
    let home = Home::new();
    home.stub("gemini");
    let cliws = |args: &[&str]| home.cliws_finding(home.path("bin").into(), args);
    cliws(&["sync", "--init"]).ok();
    let shared = home.path("cliws-home/config/shared/mcp.toml");
    let share = |text: &str| std::fs::write(&shared, text).unwrap();
    let example = std::fs::read_to_string(&shared).unwrap();
    assert!(example.contains("#[mcp_servers."), "{example}");
    let settings = home.path("gemini/.gemini/settings.json");
    std::fs::create_dir_all(settings.parent().unwrap()).unwrap();
    let mine = "{\n  \"theme\": \"Dark\",\n  \"mcpServers\": {\n    \"mine\": {\n      \
                \"command\": \"my-server\",\n      \"args\": [\"hunter2\"]\n    }\n  }\n}\n";
    std::fs::write(&settings, mine).unwrap();
    let text = || std::fs::read_to_string(&settings).unwrap();
    let json = || serde_json::from_str::<serde_json::Value>(&text()).unwrap()["mcpServers"].clone();
    let issues = "[mcp_servers.issues]\ncommand = 'npx'\nargs = ['-y', 'issues']\n\
                  env_vars = ['ISSUES_TOKEN']\n";
    let docs = "[mcp_servers.docs]\nurl = 'https://x.example/mcp'\n";
    share(&format!("{issues}{docs}"));

    // Shown first. The user's own server isn't.
    let shown = cliws(&["sync"]).ok().out;
    assert!(shown.contains("+ \"docs\": {\"httpUrl\":"), "{shown}");
    assert!(
        shown.contains("\"ISSUES_TOKEN\":\"$ISSUES_TOKEN\""),
        "{shown}"
    );
    assert!(!shown.contains("hunter2"), "{shown}");
    assert_eq!(text(), mine);

    let written = cliws(&["sync", "--apply"]).ok().out;
    assert!(written.contains("Backup: "), "{written}");
    assert!(text().starts_with(mine.trim_end_matches("\n  }\n}\n")));
    assert_eq!(json()["issues"]["env"]["ISSUES_TOKEN"], "$ISSUES_TOKEN");
    assert_eq!(json()["docs"]["httpUrl"], "https://x.example/mcp");
    assert_eq!(
        cliws(&["sync"]).ok().out.lines().last(),
        Some("Everything is up to date.")
    );

    // One changed, one gone.
    share(&issues.replace("npx", "bunx"));
    cliws(&["sync", "--apply"]).ok();
    assert_eq!(json()["issues"]["command"], "bunx");
    assert_eq!(json()["docs"], serde_json::Value::Null);
    assert_eq!(json()["mine"]["command"], "my-server");

    // A name the user has too.
    share("[mcp_servers.mine]\ncommand = 'other'\n");
    let shown = cliws(&["sync", "--apply"]).ok().out;
    assert!(shown.contains("the server \"mine\""), "{shown}");
    assert_eq!(text(), mine);

    // One mistake, and nothing is written, the instructions included.
    std::fs::write(shared.with_file_name("instructions.md"), "Be brief.\n").unwrap();
    for (wrong, message) in [
        (
            "[mcp_servers.x]\ncommand = 'a'\ntimeout = 3\n",
            "\"timeout\"",
        ),
        (
            "[mcp_servers.x]\nurl = 'https://a:hunter3@b.example'\n",
            "`env_vars` or `bearer_token_env_var`",
        ),
        (
            "[mcp_servers.x]\nurl = 'https://b.example/ghp_hunter3hunter3'\n",
            "\"ghp_...\"",
        ),
    ] {
        share(wrong);
        let ran = cliws(&["sync", "--apply"]);
        assert_ne!(ran.code, Some(0));
        assert!(
            ran.err.contains("mcp.toml") && ran.err.contains(message),
            "{}",
            ran.err
        );
        assert!(!ran.err.contains("hunter3"), "{}", ran.err);
        assert!(!home.path("gemini/.gemini/GEMINI.md").exists());
        assert_eq!(text(), mine);
    }
    for file in everything_in(&home.path("cliws-home/data/logs")) {
        let log = std::fs::read_to_string(file).unwrap();
        for part in ["issues", "ISSUES_TOKEN", "x.example", "hunter"] {
            assert!(!log.contains(part), "{part:?} in the log:\n{log}");
        }
    }
}

#[test]
fn servers_reach_copilot_and_codex_in_their_own_formats() {
    let home = Home::new();
    home.stub("copilot");
    home.stub("codex");
    let cliws = |args: &[&str]| home.cliws_finding(home.path("bin").into(), args);
    let shared = home.path("cliws-home/config/shared/mcp.toml");
    std::fs::create_dir_all(shared.parent().unwrap()).unwrap();
    std::fs::write(
        &shared,
        "[mcp_servers.issues]\ncommand = 'npx'\nenv_vars = ['ISSUES_TOKEN']\n",
    )
    .unwrap();
    let config = home.path("codex/config.toml");
    std::fs::create_dir_all(config.parent().unwrap()).unwrap();
    let mine = "model = \"x\" # hunter2\r\n\r\n[tools]\r\nweb = true\r\n";
    std::fs::write(&config, mine).unwrap();

    let shown = cliws(&["sync"]).ok().out;
    let line = "+ mcp_servers.issues = { command = \"npx\", env_vars = [\"ISSUES_TOKEN\"] }";
    assert!(shown.contains(line), "{shown}");
    assert!(shown.contains("mcp-config.json (new)"), "{shown}");
    assert!(!shown.contains("hunter2"), "{shown}");
    cliws(&["sync", "--apply"]).ok();
    let ours = "\r\n[mcp_servers.issues]\r\ncommand = \"npx\"\r\nenv_vars = [\"ISSUES_TOKEN\"]\r\n";
    assert_eq!(
        std::fs::read_to_string(&config).unwrap(),
        format!("{mine}{ours}")
    );
    let copilot = std::fs::read(home.path("copilot/mcp-config.json")).unwrap();
    let copilot: serde_json::Value = serde_json::from_slice(&copilot).unwrap();
    assert_eq!(
        copilot["mcpServers"]["issues"]["env"]["ISSUES_TOKEN"],
        "${ISSUES_TOKEN}"
    );

    // Broken: left alone, and the other one still goes on.
    let broken = "model = hunter2\n";
    std::fs::write(&config, broken).unwrap();
    std::fs::write(&shared, "").unwrap();
    let ran = cliws(&["sync", "--apply"]).started_nothing();
    assert_eq!(ran.code, Some(1), "{}", ran.out);
    assert!(
        ran.out.contains("isn't valid TOML, see line 1"),
        "{}",
        ran.out
    );
    assert!(!ran.out.contains("hunter2"), "{}", ran.out);
    assert_eq!(std::fs::read_to_string(&config).unwrap(), broken);
    let copilot = std::fs::read_to_string(home.path("copilot/mcp-config.json")).unwrap();
    assert!(!copilot.contains("issues"), "{copilot}");
}

/// Put a real program called claude on PATH that writes each of its arguments
/// on a line of `seen.txt` next to it.
fn claude_that_writes_its_arguments(home: &Home) -> PathBuf {
    let bin = home.path("bin");
    if cfg!(windows) {
        let source = "using System; using System.IO; public static class P { \
                      public static void Main(string[] args) { \
                      File.AppendAllText(AppDomain.CurrentDomain.BaseDirectory + \"seen.txt\", \
                      string.Join(\"\\n\", args) + \"\\n\"); } }";
        let made = Command::new("powershell")
            .args(["-NoProfile", "-Command"])
            .arg("Add-Type -OutputType ConsoleApplication -OutputAssembly $env:OUT -TypeDefinition $env:SOURCE")
            .env("OUT", bin.join("claude.exe"))
            .env("SOURCE", source)
            .status();
        assert!(made.unwrap().success());
    } else {
        home.stub("claude"); // sets what it takes to run it
        let script = "#!/bin/sh\nprintf '%s\\n' \"$@\" >> \"$(dirname \"$0\")/seen.txt\"\n";
        std::fs::write(bin.join("claude"), script).unwrap();
    }
    bin.join("seen.txt")
}

/// Run `lines` in the shell they are written for.
fn run_in_shell(home: &Home, lines: &[&str]) {
    let cliws = Path::new(env!("CARGO_BIN_EXE_cliws")).parent().unwrap();
    let mut path = vec![home.path("bin"), cliws.to_owned()];
    path.extend(std::env::split_paths(&std::env::var_os("PATH").unwrap()));
    let mut shell = if cfg!(windows) {
        let script = home.path("lines.ps1");
        std::fs::write(&script, lines.join("\r\n")).unwrap();
        let mut shell = Command::new("powershell");
        shell.args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-File"]);
        shell.arg(script);
        shell
    } else {
        let mut shell = Command::new("sh");
        shell.arg("-c").arg(lines.join("\n"));
        shell
    };
    let path = std::env::join_paths(path).unwrap();
    shell.current_dir(home.path("projects"));
    let ran = shell.envs(home.env()).env("PATH", path).status();
    assert!(ran.unwrap().success());
}

#[test]
fn the_commands_for_claude_code_give_it_the_servers_as_they_are_written() {
    let home = Home::new();
    let seen = claude_that_writes_its_arguments(&home);
    let cliws = |args: &[&str]| home.cliws_finding(home.path("bin").into(), args).ok().out;
    let shared = home.path("cliws-home/config/shared/mcp.toml");
    std::fs::create_dir_all(shared.parent().unwrap()).unwrap();
    let docs = "[mcp_servers.docs]\nurl = 'https://x.example/mcp?a=1&b=2'\n\
                bearer_token_env_var = 'DOCS_TOKEN'\n";
    let issues = "[mcp_servers.issues]\ncommand = 'npx'\nenv_vars = ['ISSUES_TOKEN']\n\
                  args = ['-y', '@example/issues', '--', 'it''s', 'a b', '$HOME;ls', '1.50', 'C:\\x y\\z']\n"
        .replace("'it''s'", "\"it's\"");
    std::fs::write(&shared, format!("{docs}{issues}")).unwrap();
    let lines_of = |out: &str| -> Vec<String> {
        let lines = out.lines().filter_map(|line| line.strip_prefix("  "));
        let is_command =
            |line: &&str| line.starts_with("claude ") || line.starts_with("cliws run ");
        lines.filter(is_command).map(str::to_owned).collect()
    };

    let out = cliws(&["sync", "--apply"]);
    let shell = if cfg!(windows) {
        "in PowerShell:"
    } else {
        "in a POSIX shell, such as bash or zsh:"
    };
    assert!(out.contains(shell), "{out}");
    let lines = lines_of(&out);
    assert_eq!(lines.len(), 2, "{out}");
    assert!(lines[1].starts_with("claude mcp add"), "{out}");
    assert!(!seen.exists(), "cliws started claude");

    run_in_shell(&home, &lines.iter().map(String::as_str).collect::<Vec<_>>());
    let expected = [
        "mcp",
        "add",
        "--scope",
        "user",
        "--header",
        "Authorization: Bearer ${DOCS_TOKEN}",
        "--transport",
        "http",
        "docs",
        "https://x.example/mcp?a=1&b=2",
        "mcp",
        "add",
        "--scope",
        "user",
        "--env",
        "ISSUES_TOKEN=${ISSUES_TOKEN}",
        "--transport",
        "stdio",
        "issues",
        "--",
        "npx",
        "-y",
        "@example/issues",
        "--",
        "it's",
        "a b",
        "$HOME;ls",
        "1.50",
        r"C:\x y\z",
    ];
    let given = std::fs::read_to_string(&seen).unwrap();
    assert_eq!(given.lines().collect::<Vec<_>>(), expected);

    // Shown once, and again by name.
    assert_eq!(lines_of(&cliws(&["sync"])), [""; 0]);
    assert_eq!(lines_of(&cliws(&["sync", "--tool", "claude"])), lines);
    std::fs::write(&shared, "").unwrap();
    let gone = cliws(&["sync"]);
    let remove = [
        "claude mcp remove --scope user docs",
        "claude mcp remove --scope user issues",
    ];
    assert_eq!(lines_of(&gone), remove);
    assert!(gone.contains("sign-in"), "{gone}");
    // Also these, for someone who hasn't run them yet.
    cliws(&["sync", "--apply"]);
    assert_eq!(lines_of(&cliws(&["sync"])), [""; 0]);
    let again = cliws(&["sync", "--tool", "claude"]);
    assert_eq!(lines_of(&again), remove);
}

/// PowerShell gives a `.cmd` its arguments without quotes, and then cmd would
/// run what comes after the `&`.
#[test]
#[cfg(windows)]
fn a_web_address_never_runs_anything_when_claude_is_a_cmd() {
    let home = Home::new();
    let seen = claude_that_writes_its_arguments(&home);
    let bin = home.path("bin");
    std::fs::rename(bin.join("claude.exe"), bin.join("real.exe")).unwrap();
    std::fs::write(bin.join("claude.cmd"), "@\"%~dp0real.exe\" %*\r\n").unwrap();
    let shared = home.path("cliws-home/config/shared/mcp.toml");
    std::fs::create_dir_all(shared.parent().unwrap()).unwrap();
    let ran = bin.join("ran.txt");
    let url = "https://x.example/%USERNAME%?a=1&echo.>ran.txt";
    std::fs::write(&shared, format!("[mcp_servers.docs]\nurl = '{url}'\n")).unwrap();

    let out = home.cliws_finding(bin.clone().into(), &["sync"]).ok().out;
    let line = out.lines().find(|line| line.contains("mcp add")).unwrap();
    run_in_shell(&home, &["Set-Location ../bin", line.trim()]);
    let given = std::fs::read_to_string(&seen).unwrap();
    assert_eq!(given.lines().last(), Some(url));
    assert!(!ran.exists());
}

#[test]
fn a_profile_and_the_usual_config_directory_each_get_the_shared_files() {
    let home = Home::new();
    let seen = claude_that_writes_its_arguments(&home);
    let cliws = |args: &[&str]| home.cliws_finding(home.path("bin").into(), args);
    let work = home.path("claude-work");
    std::fs::create_dir_all(&work).unwrap();
    let dir = work.to_str().unwrap();
    let add = [
        "profile",
        "add",
        "work",
        "--tool",
        "claude",
        "--config-dir",
        dir,
    ];
    cliws(&add).ok();
    cliws(&["sync", "--init"]).ok();
    let shared = home.path("cliws-home/config/shared");
    std::fs::write(shared.join("instructions.md"), "Be brief.\n").unwrap();
    let server = "[mcp_servers.x]\ncommand = 'a b'\nenv_vars = ['X_TOKEN']\n";
    std::fs::write(shared.join("mcp.toml"), server).unwrap();

    let usual = cliws(&["sync", "--apply"]).ok().out;
    assert!(usual.contains("aren't included: work."), "{usual}");
    assert!(home.path("claude/CLAUDE.md").exists() && !work.join("CLAUDE.md").exists());

    let out = cliws(&["sync", "--profile", "work", "--apply"]).ok().out;
    assert!(
        std::fs::read_to_string(work.join("CLAUDE.md"))
            .unwrap()
            .contains("Be brief.")
    );
    assert!(!seen.exists(), "cliws started claude");
    let lines: Vec<&str> = out
        .lines()
        .filter_map(|line| line.strip_prefix("  "))
        .collect();
    let lines: Vec<&str> = lines
        .into_iter()
        .filter(|line| line.starts_with("cliws "))
        .collect();
    assert_eq!(lines.len(), 1, "{out}");
    run_in_shell(&home, &lines);
    let given = std::fs::read_to_string(&seen).unwrap();
    let expected = [
        "mcp",
        "add",
        "--scope",
        "user",
        "--env",
        "X_TOKEN=${X_TOKEN}",
        "--transport",
        "stdio",
        "x",
        "--",
        "a b",
    ];
    assert_eq!(given.lines().collect::<Vec<_>>(), expected);

    let refused = cliws(&["sync", "--profile", "work", "--tool", "claude"]);
    assert_ne!(refused.code, Some(0));
    let refused = cliws(&["sync", "--profile", "home"]);
    assert_ne!(refused.code, Some(0));
    assert!(refused.err.contains("profile \"home\""), "{}", refused.err);
}

#[test]
fn config_sync_writes_also_when_nobody_reads_its_output() {
    // `cliws sync --apply | head -1`
    use std::process::Stdio;
    let home = Home::new();
    home.stub("claude");
    let shared = home.path("cliws-home/config/shared/instructions.md");
    std::fs::create_dir_all(shared.parent().unwrap()).unwrap();
    std::fs::write(&shared, "Be brief.\n").unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_cliws"))
        .args(["sync", "--apply"])
        .envs(home.env())
        .env("PATH", home.path("bin"))
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    drop(child.stdout.take());
    assert_eq!(child.wait().unwrap().code(), Some(0));
    let written = std::fs::read_to_string(home.path("claude/CLAUDE.md")).unwrap();
    assert!(written.contains("Be brief."), "{written}");
}

#[test]
fn a_closed_pipe_is_not_an_error() {
    // `cliws ws icons | head -1`: the reader leaves before we're done.
    use std::process::Stdio;
    let home = Home::new();
    let mut child = Command::new(env!("CARGO_BIN_EXE_cliws"))
        .args(["ws", "icons"].map(OsString::from))
        .env("CLIWS_HOME", home.path("cliws-home"))
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    drop(child.stdout.take());
    let output = child.wait_with_output().unwrap();
    assert_eq!(output.status.code(), Some(0));
    assert_eq!(String::from_utf8_lossy(&output.stderr), "");
}
