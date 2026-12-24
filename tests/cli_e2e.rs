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
