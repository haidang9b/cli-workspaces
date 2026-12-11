//! `termdock` with no arguments: the terminal manager.
//!
//! A frame for managing sessions — the workspace list, tabs, git status, and
//! popups — around the real terminal of the focused session. Each session is
//! a real CLI or shell in its own pseudo-terminal. termdock draws its screen
//! and forwards the keys you press; it never types into a session itself.

pub mod activity;
pub mod app;
pub mod form;
pub mod keys;
pub mod layout;
pub mod render;

use std::io::{self, IsTerminal, Stdout};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::thread;
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail};
use crossterm::event::{
    self, DisableBracketedPaste, DisableMouseCapture, EnableBracketedPaste, EnableMouseCapture,
};
use crossterm::execute;
use crossterm::terminal::{
    EnterAlternateScreen, LeaveAlternateScreen, disable_raw_mode, enable_raw_mode,
};
use ratatui::Terminal;
use ratatui::backend::CrosstermBackend;

use crate::config::Config;
use crate::paths::Paths;

use app::{App, Msg};

/// At most this often the screen is redrawn (about 60 frames a second).
const FRAME: Duration = Duration::from_millis(16);
/// Housekeeping interval: exits, badges, git status.
const TICK: Duration = Duration::from_millis(200);
/// Longest time spent applying queued messages before drawing again.
const DRAIN_BUDGET: Duration = Duration::from_millis(12);

pub fn run(paths: &Paths) -> Result<i32> {
    if !io::stdin().is_terminal() || !io::stdout().is_terminal() {
        bail!(
            "the termdock TUI needs an interactive terminal; \
             for scripts use a subcommand (see `termdock --help`)"
        );
    }
    let config = Config::load(&paths.config_file())?;
    let (tx, rx) = mpsc::channel::<Msg>();

    let mut screen = Screen::enter()?;
    let size = screen
        .terminal
        .size()
        .context("reading the terminal size")?;
    spawn_input_thread(tx.clone())?;
    let mut app = App::new(paths.clone(), config, tx, (size.width, size.height));
    tracing::info!("tui started");

    let result = event_loop(&mut screen.terminal, &mut app, &rx);
    app.shutdown();
    drop(screen);
    tracing::info!("tui closed");
    result.map(|()| 0)
}

fn event_loop(
    terminal: &mut Terminal<CrosstermBackend<Stdout>>,
    app: &mut App,
    rx: &mpsc::Receiver<Msg>,
) -> Result<()> {
    let mut last_draw = Instant::now() - FRAME;
    let mut last_tick = Instant::now();
    app.tick(Instant::now());
    loop {
        let now = Instant::now();
        if app.dirty && now.duration_since(last_draw) >= FRAME {
            terminal
                .draw(|frame| render::draw(app, frame))
                .context("drawing the screen")?;
            app.dirty = false;
            last_draw = now;
        }
        if app.quit {
            return Ok(());
        }

        let mut wait = TICK.saturating_sub(now.duration_since(last_tick));
        if app.dirty {
            wait = wait.min(FRAME.saturating_sub(now.duration_since(last_draw)));
        }
        match rx.recv_timeout(wait) {
            Ok(msg) => {
                let start = Instant::now();
                app.handle(msg, start);
                while start.elapsed() < DRAIN_BUDGET {
                    match rx.try_recv() {
                        Ok(msg) => app.handle(msg, Instant::now()),
                        Err(_) => break,
                    }
                }
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return Ok(()),
        }
        if last_tick.elapsed() >= TICK {
            last_tick = Instant::now();
            app.tick(last_tick);
        }
    }
}

/// Reads terminal input on its own thread. Events that arrive together are
/// sent together, so the app can tell a paste (a burst) from typing.
fn spawn_input_thread(tx: mpsc::Sender<Msg>) -> Result<()> {
    thread::Builder::new()
        .name("tui-input".into())
        .spawn(move || {
            while let Ok(first) = event::read() {
                let mut batch = vec![first];
                while batch.len() < 4096 && event::poll(Duration::from_millis(1)).unwrap_or(false) {
                    match event::read() {
                        Ok(event) => batch.push(event),
                        Err(_) => break,
                    }
                }
                if tx.send(Msg::Input(batch)).is_err() {
                    break;
                }
            }
        })
        .context("starting the input thread")?;
    Ok(())
}

/// The terminal in TUI mode. Dropping it (or a panic) puts it back.
struct Screen {
    terminal: Terminal<CrosstermBackend<Stdout>>,
}

impl Screen {
    fn enter() -> Result<Self> {
        enable_raw_mode().context("switching the terminal to raw mode")?;
        install_panic_restore();
        let mut stdout = io::stdout();
        let entered = execute!(stdout, EnterAlternateScreen, EnableMouseCapture);
        if let Err(err) = entered {
            restore();
            return Err(err).context("setting up the screen");
        }
        // On Windows a paste arrives as key presses (see `app::paste_text`);
        // asking for bracketed paste there would only add escape codes.
        if cfg!(unix) {
            let _ = execute!(stdout, EnableBracketedPaste);
        }
        let terminal = match Terminal::new(CrosstermBackend::new(stdout)) {
            Ok(terminal) => terminal,
            Err(err) => {
                restore();
                return Err(err).context("setting up the screen");
            }
        };
        Ok(Self { terminal })
    }
}

impl Drop for Screen {
    fn drop(&mut self) {
        restore();
        let _ = self.terminal.show_cursor();
    }
}

/// Undo everything `Screen::enter` did. Safe to call more than once.
fn restore() {
    let mut stdout = io::stdout();
    if cfg!(unix) {
        let _ = execute!(stdout, DisableBracketedPaste);
    }
    let _ = execute!(
        stdout,
        DisableMouseCapture,
        LeaveAlternateScreen,
        crossterm::cursor::Show
    );
    let _ = disable_raw_mode();
}

/// Put the terminal back before a panic message is printed, so the message
/// is readable and the shell isn't left in raw mode.
fn install_panic_restore() {
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        restore();
        previous(info);
    }));
}
