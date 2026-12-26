//! End to end: run the real `cliws` binary in a pseudo-terminal, drive it
//! with key presses the way a person would, and read its screen.
//!
//! Run with `cargo test --test tui_e2e -- --nocapture` to see the screens.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::mpsc::{self, Receiver};
use std::time::{Duration, Instant, SystemTime};

use cli_workspaces::adapters;
use cli_workspaces::paths::strip_verbatim;
use cli_workspaces::pty::{Event, Session, Size, SpawnSpec};

const PREFIX: u8 = 0x1d; // Ctrl+]
const TIMEOUT: Duration = Duration::from_secs(30);

/// What every `cliws` here is started with: everything it keeps and finds is
/// inside `home`. Also what the CLIs saved, in a directory with the name of each:
/// the conversations of the person running the tests are none of ours. Programs
/// in `home/bin` are found before any other.
fn env(home: &Path) -> Vec<(String, OsString)> {
    let mut env = vec![
        ("CLIWS_HOME".to_owned(), home.as_os_str().to_owned()),
        ("CLIWS_LOG".to_owned(), "debug".into()),
        ("RAN".to_owned(), home.join("ran.txt").into()),
    ];
    for adapter in adapters::all() {
        let var = adapter.config_dir_var().or_else(|| adapter.home_dir_var());
        let var = var.expect("without one, its real directory would be listed");
        env.push((var.to_owned(), home.join(adapter.id().as_str()).into()));
    }
    let path = std::env::var_os("PATH").unwrap_or_default();
    let search = [home.join("bin")]
        .into_iter()
        .chain(std::env::split_paths(&path));
    env.push(("PATH".to_owned(), std::env::join_paths(search).unwrap()));
    env
}

/// Run a `cliws` command that has to work.
fn cliws(home: &Path, args: &[&str]) {
    let mut command = Command::new(env!("CARGO_BIN_EXE_cliws"));
    let output = command.args(args).envs(env(home)).output().unwrap();
    assert!(output.status.success(), "{args:?}: {output:?}");
}

/// For every CLI a program with its name, so that no test can start a real one.
/// It sets the terminal's title and says how it was started: its arguments on
/// the screen, and the rest in `ran.txt` too.
fn stub_clis(home: &Path) {
    let bin = home.join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    let (extension, script) = if cfg!(windows) {
        (
            ".cmd",
            "@echo off\r\ntitle * About the login test\r\necho started with %*\r\n\
             >>\"%RAN%\" echo %CLIWS_WORKSPACE%;%*;%CD%;%CLAUDE_CONFIG_DIR%\r\n",
        )
    } else {
        (
            "",
            "#!/bin/sh\nprintf '\\033]0;* About the login test\\007'\necho \"started with $*\"\n\
             echo \"$CLIWS_WORKSPACE;$*;$PWD;$CLAUDE_CONFIG_DIR\" >>\"$RAN\"\n",
        )
    };
    for adapter in adapters::all() {
        let file = bin.join(format!("{}{extension}", adapter.binary_name()));
        std::fs::write(&file, script).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
    }
}

/// How the stub was started each time: its workspace, arguments, directory and
/// config directory.
fn ran(home: &Path) -> Vec<[String; 4]> {
    let text = std::fs::read_to_string(home.join("ran.txt")).unwrap_or_default();
    let run = |line: &str| {
        let parts: Vec<String> = line.split(';').map(str::to_owned).collect();
        parts.try_into().expect("four parts")
    };
    text.lines().map(run).collect()
}

/// A conversation as Claude Code saves it in `config_dir`, used `minutes` ago in `cwd`.
fn saved_session(config_dir: &Path, id: &str, cwd: &Path, title: &str, minutes: u64) {
    let project = config_dir.join("projects").join("-somewhere");
    std::fs::create_dir_all(&project).unwrap();
    let lines = [
        serde_json::json!({
            "type": "user", "entrypoint": "cli", "cwd": cwd, "sessionId": id,
            "message": { "role": "user", "content": "the sign-in test fails on Mondays" },
        }),
        serde_json::json!({ "type": "ai-title", "aiTitle": title, "sessionId": id }),
    ];
    let file = project.join(format!("{id}.jsonl"));
    std::fs::write(&file, lines.map(|line| format!("{line}\n")).concat()).unwrap();
    let file = std::fs::File::options().write(true).open(file).unwrap();
    file.set_modified(SystemTime::now() - Duration::from_secs(60 * minutes))
        .unwrap();
}

/// Everything in the files under `dir`.
fn everything_in(dir: &Path) -> String {
    let mut all = String::new();
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        all += &if path.is_dir() {
            everything_in(&path)
        } else {
            String::from_utf8_lossy(&std::fs::read(&path).unwrap()).into_owned()
        };
    }
    all
}

struct Driver {
    session: Session,
    rx: Receiver<Event>,
}

impl Driver {
    fn start(home: &Path, cwd: &Path) -> Self {
        let spec = SpawnSpec {
            program: PathBuf::from(env!("CARGO_BIN_EXE_cliws")),
            args: vec![OsString::from("tui")],
            cwd: cwd.to_path_buf(),
            env: env(home),
        };
        let (tx, rx) = mpsc::channel();
        let session = Session::spawn(&spec, Size::new(30, 110), None, move |event| {
            let _ = tx.send(event);
        })
        .expect("start cliws");
        Self { session, rx }
    }

    fn pump(&mut self, for_how_long: Duration) {
        let until = Instant::now() + for_how_long;
        while let Some(left) = until.checked_duration_since(Instant::now()) {
            match self.rx.recv_timeout(left.min(Duration::from_millis(50))) {
                Ok(Event::Output(bytes)) => self.session.feed(&bytes),
                Ok(Event::Closed) => break,
                Err(_) => {}
            }
        }
    }

    fn screen(&self) -> String {
        self.session.screen().contents()
    }

    fn wait_for(&mut self, what: &str, ok: impl Fn(&str) -> bool) {
        let deadline = Instant::now() + TIMEOUT;
        while Instant::now() < deadline {
            self.pump(Duration::from_millis(100));
            if ok(&self.screen()) {
                return;
            }
        }
        panic!("timed out waiting for {what}; screen:\n{}", self.screen());
    }

    fn wait_text(&mut self, text: &str) {
        self.wait_for(text, |screen| screen.contains(text));
    }

    fn send(&mut self, bytes: &[u8]) {
        self.session.send(bytes.to_vec());
        // Let cliws read each key on its own, as typed keys would arrive.
        self.pump(Duration::from_millis(150));
    }

    fn type_text(&mut self, text: &str) {
        for c in text.chars() {
            self.send(c.to_string().as_bytes());
        }
    }

    /// Go to `workspace` in the list on the left, and open its menu.
    fn open_menu(&mut self, workspace: &str) {
        self.send(b"\x1b[A\x1b[A\x1b[A");
        let selected = |screen: &str| {
            let mut rows = screen.lines();
            rows.any(|row| row.starts_with('›') && row.contains(workspace))
        };
        for _ in 0..3 {
            if !selected(&self.screen()) {
                self.send(b"\x1b[B");
            }
        }
        self.wait_for(workspace, selected);
        self.send(b"\r");
        self.wait_text("Resume…");
    }

    /// Choose Resume… in the menu of `workspace`.
    fn resume_in(&mut self, workspace: &str) {
        self.open_menu(workspace);
        self.send(b"\x1b[A"); // it's the last one
        self.send(b"\r");
        self.wait_text("every folder on disk, not only");
    }

    /// Wait until the list shows exactly these, in this order.
    fn wait_listed(&mut self, titles: &[&str]) {
        self.wait_for(&format!("the list {titles:?}"), |screen| {
            let rows: Vec<&str> = screen
                .lines()
                .filter(|row| row.contains("claude"))
                .collect();
            rows.len() == titles.len()
                && rows
                    .iter()
                    .zip(titles)
                    .all(|(row, title)| row.contains(title))
        });
    }

    fn wait_exit(&mut self) -> u32 {
        let deadline = Instant::now() + TIMEOUT;
        loop {
            self.pump(Duration::from_millis(100));
            if let Some(code) = self.session.try_wait() {
                return code;
            }
            assert!(
                Instant::now() < deadline,
                "cliws didn't exit; screen:\n{}",
                self.screen()
            );
        }
    }

    fn show(&self, title: &str) {
        println!("----- {title} -----\n{}\n", self.screen());
    }
}

#[test]
fn create_a_workspace_open_a_shell_and_quit() {
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path().join("cliws-home");
    let project = tmp.path().join("proj");
    std::fs::create_dir_all(&project).unwrap();

    let mut td = Driver::start(&home, &project);
    td.wait_text("+ New workspace");
    td.show("start");

    // No workspaces yet, so the button is selected: Enter opens the form.
    td.send(b"\r");
    td.wait_text("Preview");
    td.type_text("demo");
    td.send(b"\t\t\x1b[C"); // to Icon, then → picks the first built-in icon
    td.send(b"\t\x1b[C\x1b[C"); // to Color, → → picks the second color
    td.show("form");
    td.send(b"\r");
    td.wait_text("Saved workspace");
    td.show("saved");

    // Enter on the new workspace: the Open menu, with Shell first.
    td.send(b"\r");
    td.wait_text("Open in");
    td.show("open menu");
    td.send(b"\r");
    // The tab: "demo: shell", or "demo: cmd" once the shell sets its title.
    td.wait_for("the shell's tab", |screen| {
        screen
            .lines()
            .next()
            .is_some_and(|bar| bar.contains("demo: "))
    });
    td.pump(Duration::from_secs(2)); // let the shell print its prompt

    td.type_text("echo hello-from-tab");
    td.send(b"\r");
    td.wait_for("the echo output", |screen| {
        screen.matches("hello-from-tab").count() >= 2
    });
    td.show("shell tab");

    // A second tab, then the prefix commands to switch and quit.
    td.send(&[PREFIX]);
    td.send(b"n");
    td.wait_text("Start a new session in:");
    td.send(b"\x1b");
    td.send(&[PREFIX]);
    td.send(b"q");
    td.wait_text("still running");
    td.show("quit?");
    td.send(b"y");

    assert_eq!(td.wait_exit(), 0);

    let config = std::fs::read_to_string(home.join("config").join("config.toml")).unwrap();
    assert!(
        config.contains("[workspaces.demo]"),
        "config was:\n{config}"
    );
    assert!(config.contains("icon = \"dot\""), "config was:\n{config}");
    assert!(
        config.contains("color = \"orange\""),
        "config was:\n{config}"
    );
}

#[test]
fn a_saved_session_comes_back_in_a_tab_and_goes_on_again_after_it_ended() {
    // Under its real name, as a CLI saves the directory it was started in.
    let real = std::env::temp_dir().canonicalize().unwrap();
    let tmp = tempfile::tempdir_in(strip_verbatim(real)).unwrap();
    let home = tmp.path().join("cliws-home");
    let [shop, docs, account] = ["shop", "docs", "claude-work"].map(|name| tmp.path().join(name));
    for dir in [&shop, &docs] {
        std::fs::create_dir_all(dir).unwrap();
    }
    stub_clis(&home);
    cliws(&home, &["ws", "add", "shop", shop.to_str().unwrap()]);
    cliws(&home, &["ws", "add", "docs", docs.to_str().unwrap()]);
    let config_dir = ["--config-dir", account.to_str().unwrap()];
    cliws(
        &home,
        &[
            &["profile", "add", "work", "--tool", "claude"],
            &config_dir[..],
        ]
        .concat(),
    );
    let own = home.join("claude");
    saved_session(&own, "1111-login", &shop, "Fix the login test", 180);
    saved_session(&own, "2222-trang", &shop, "Sửa trang Đà Nẵng", 20);
    saved_session(&own, "3333-guide", &docs, "Write the guide", 10);
    saved_session(&account, "4444-work", &shop, "About the summer sale", 0);

    let mut td = Driver::start(&home, tmp.path());
    td.wait_text("+ New workspace");
    td.resume_in("shop");
    let shops = [
        "About the summer sale",
        "Sửa trang Đà Nẵng",
        "Fix the login test",
    ];
    td.wait_listed(&shops);
    td.show("resume");
    td.send(b"\t");
    td.wait_listed(&[shops[0], "Write the guide", shops[1], shops[2]]);
    td.type_text("da nang");
    td.wait_listed(&[shops[1]]);
    td.send(b"\x15"); // Ctrl+U: empty the field
    assert!(ran(&home).is_empty(), "nothing starts before one is picked");

    // One of another workspace opens there, and `r` goes on with the same one.
    td.type_text("guide");
    td.send(b"\r");
    td.wait_text("started with --resume 3333-guide");
    td.wait_text("ended (exit code 0)");
    td.show("resumed");
    td.send(b"r");
    td.wait_for("the second run", |_| ran(&home).len() == 2);
    td.wait_text("ended (exit code 0)");
    for [workspace, args, cwd, config_dir] in ran(&home) {
        assert_eq!([&*workspace, &*args], ["docs", "--resume 3333-guide"]);
        assert_eq!(
            Path::new(&cwd).canonicalize().unwrap(),
            docs.canonicalize().unwrap()
        );
        assert_eq!(Path::new(&config_dir), own);
    }

    // One of a profile goes on with its account. Something wrote to it just now.
    td.send(&[PREFIX]);
    td.send(b"w");
    td.resume_in("shop");
    td.wait_listed(&shops);
    td.send(b"\r");
    td.wait_text("may still be running");
    td.show("still running?");
    assert_eq!(ran(&home).len(), 2);
    td.send(b"y");
    td.wait_text("started with --resume 4444-work");
    td.wait_text("ended (exit code 0)");
    let [workspace, _, _, config_dir] = ran(&home).pop().unwrap();
    assert_eq!(workspace, "shop");
    assert_eq!(Path::new(&config_dir), account);

    td.send(&[PREFIX]);
    td.send(b"q");
    assert_eq!(td.wait_exit(), 0);
    let written = everything_in(&home.join("config")) + &everything_in(&home.join("data"));
    assert!(
        written.contains("session ended"),
        "the log is there: {written}"
    );
    for text in ["login test", "Nẵng", "the guide", "summer sale", "Mondays"] {
        assert!(
            !written.contains(text),
            "{text:?} was saved or logged: {written}"
        );
    }
}

#[test]
fn a_saved_command_starts_from_the_menu_and_again_after_it_ended() {
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path().join("cliws-home");
    let shop = tmp.path().join("shop");
    std::fs::create_dir_all(&shop).unwrap();
    stub_clis(&home);
    cliws(&home, &["ws", "add", "shop", shop.to_str().unwrap()]);
    // It prints a line, and says where it ran the way the stubs do.
    let line = if cfg!(windows) {
        r#"echo "Ready on port 5173"&& echo %CLIWS_WORKSPACE%;dev;%CD%;>>"%RAN%""#
    } else {
        r#"echo "Ready on port 5173" && echo "$CLIWS_WORKSPACE;dev;$PWD;" >>"$RAN""#
    };
    let command = format!("dev={line}");
    cliws(&home, &["ws", "set", "shop", "--command", &command]);

    let mut td = Driver::start(&home, tmp.path());
    td.wait_text("+ New workspace");
    td.open_menu("shop");
    td.show("a workspace's menu");
    let menu = td.screen();
    let row = |text: &str| menu.lines().position(|row| row.contains(text));
    let (cli, dev, resume) = (row("Codex CLI"), row("dev  echo"), row("Resume…"));
    assert!(dev.is_some() && cli < dev && dev < resume, "{menu}");
    assert!(ran(&home).is_empty(), "nothing starts before one is picked");

    td.send(b"\x1b[A\x1b[A"); // the one before Resume…
    td.send(b"\r");
    td.wait_text("ended (exit code 0)");
    td.show("the command ended");
    let named = |screen: &str| {
        let bar = screen.lines().next().unwrap_or_default();
        bar.contains("shop: dev") && screen.contains("Ready on port 5173")
    };
    assert!(named(&td.screen()), "{}", td.screen());
    td.send(b"r");
    td.wait_for("the second run", |_| ran(&home).len() == 2);
    td.wait_text("ended (exit code 0)");
    assert!(named(&td.screen()), "{}", td.screen());
    for [workspace, command, cwd, _] in ran(&home) {
        assert_eq!([&*workspace, &*command], ["shop", "dev"]);
        assert_eq!(
            Path::new(&cwd).canonicalize().unwrap(),
            shop.canonicalize().unwrap()
        );
    }

    td.send(&[PREFIX]);
    td.send(b"q");
    assert_eq!(td.wait_exit(), 0);
    let log = everything_in(&home.join("data").join("logs"));
    assert!(log.contains("run:dev"), "the log says what ran: {log}");
    assert!(!log.contains("Ready on port"), "its line was logged: {log}");
}

#[test]
fn a_command_that_cant_start_says_why_and_its_line_stays_out_of_the_log() {
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path().join("cliws-home");
    let shop = tmp.path().join("shop");
    std::fs::create_dir_all(&shop).unwrap();
    stub_clis(&home);
    cliws(&home, &["ws", "add", "shop", shop.to_str().unwrap()]);
    let line = "dev=echo Ready on port 5173";
    cliws(&home, &["ws", "set", "shop", "--command", line]);
    // PowerShell gets the line as an argument. This one isn't a program.
    let shell = home.join("pwsh.exe");
    std::fs::write(&shell, "not a program").unwrap();
    let file = home.join("config").join("config.toml");
    let mut config = std::fs::read_to_string(&file).unwrap();
    config += &format!("\n[tui]\nshell = '{}'\n", shell.display());
    std::fs::write(&file, &config).unwrap();

    let mut td = Driver::start(&home, tmp.path());
    td.wait_text("+ New workspace");
    td.open_menu("shop");
    td.send(b"\x1b[A\x1b[A"); // the one before Resume…
    td.send(b"\r");
    td.wait_text("couldn't start");
    td.show("it can't start");

    // A quote that got lost while the file was changed by hand.
    std::fs::write(&file, config.replace("5173\"", "5173")).unwrap();
    td.wait_text("config.toml:");
    td.show("the config can't be read");
    td.send(b"q");
    assert_eq!(td.wait_exit(), 0);
    let log = everything_in(&home.join("data").join("logs"));
    assert!(log.contains("couldn't start"), "the log is there: {log}");
    assert!(!log.contains("Ready on port"), "its line was logged: {log}");
}
