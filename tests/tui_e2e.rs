//! End to end: run the real `cliws` binary in a pseudo-terminal, drive it
//! with key presses the way a person would, and read its screen.
//!
//! Run with `cargo test --test tui_e2e -- --nocapture` to see the screens.

use std::ffi::OsString;
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver};
use std::time::{Duration, Instant};

use cli_workspaces::pty::{Event, Session, Size, SpawnSpec};

const PREFIX: u8 = 0x1d; // Ctrl+]
const TIMEOUT: Duration = Duration::from_secs(30);

struct Driver {
    session: Session,
    rx: Receiver<Event>,
}

impl Driver {
    fn start(home: &std::path::Path, cwd: &std::path::Path) -> Self {
        let spec = SpawnSpec {
            program: PathBuf::from(env!("CARGO_BIN_EXE_cliws")),
            args: vec![OsString::from("tui")],
            cwd: cwd.to_path_buf(),
            env: vec![
                ("CLIWS_HOME".into(), home.as_os_str().to_owned()),
                // The conversations of the person running the tests are none of ours.
                ("COPILOT_HOME".into(), home.join("copilot").into()),
            ],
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

    let deadline = Instant::now() + TIMEOUT;
    let code = loop {
        td.pump(Duration::from_millis(100));
        if let Some(code) = td.session.try_wait() {
            break code;
        }
        assert!(
            Instant::now() < deadline,
            "cliws didn't exit; screen:\n{}",
            td.screen()
        );
    };
    assert_eq!(code, 0);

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
