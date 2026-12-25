//! End to end: run the real `cliws` binary the way a person does in a
//! terminal, and check what it prints, its exit code and what it saved.
//!
//! No AI CLI is needed: tests that start one put a stub called `claude` on
//! PATH. Config and data stay in a temp dir (`CLIWS_HOME`).

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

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

    /// Run `cliws <args>` in `projects/`.
    fn cliws(&self, args: &[&str]) -> Ran {
        // Our stubs come first; the rest of PATH is still needed for git.
        let mut search = vec![self.path("bin")];
        search.extend(std::env::split_paths(
            &std::env::var_os("PATH").unwrap_or_default(),
        ));
        let output = Command::new(env!("CARGO_BIN_EXE_cliws"))
            .args(args)
            .current_dir(self.path("projects"))
            .env("CLIWS_HOME", self.path("cliws-home"))
            .env("CLIWS_LOG", "debug")
            // On Windows the home dir can't be moved, but Claude Code's can:
            // no test sees the user's own sessions.
            .env("CLAUDE_CONFIG_DIR", self.path("claude"))
            .env("PATH", std::env::join_paths(search).unwrap())
            .output()
            .expect("start cliws");
        Ran::new(args, output)
    }

    /// Put a program called `name` on PATH that prints its folder, one env var
    /// and its arguments, then exits with 7.
    fn stub(&self, name: &str) {
        let (file, script) = if cfg!(windows) {
            (
                format!("{name}.cmd"),
                "@echo off\r\necho cwd=%CD%\r\necho greeting=%GREETING%\r\necho args=%*\r\nexit /b 7\r\n",
            )
        } else {
            (
                name.to_owned(),
                "#!/bin/sh\necho \"cwd=$PWD\"\necho \"greeting=$GREETING\"\necho \"args=$*\"\nexit 7\n",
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
        let project = self.path("claude/projects").join(dir);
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
    let line = |key: &str| {
        ran.out
            .lines()
            .find_map(|line| line.strip_prefix(key))
            .unwrap_or_else(|| panic!("no {key} in:\n{}", ran.out))
            .trim()
            .to_owned()
    };
    assert_same_dir(&line("cwd="), &home.path("projects/api"));
    assert_eq!(line("greeting="), "hello");
    // The profile's arguments first, then the user's. cmd keeps the quotes.
    assert_eq!(line("args=").replace('"', ""), "--verbose --resume a b");
}

#[test]
fn a_secret_is_refused_and_written_nowhere() {
    let home = Home::new();
    let secret = "ghp_0123456789abcdefghijklmnopqrstuvwxyz";
    let env = format!("SETTING={secret}");
    for args in [
        ["--env", env.as_str()],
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
    home.cliws(&["history", "--tool", "gemini"])
        .refused("can't list the saved sessions of Gemini CLI yet");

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
