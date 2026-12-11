//! File logging. termdock never logs to stdout/stderr, because the TUI owns the
//! terminal. Set `TERMDOCK_LOG` (for example `debug` or `termdock=trace`) to
//! change the level; the default is `info`.

use std::path::Path;

use tracing_appender::non_blocking::WorkerGuard;
use tracing_appender::rolling::{Builder, Rotation};
use tracing_subscriber::EnvFilter;

const KEEP_LOG_FILES: usize = 7;

/// Start logging to daily files in `dir`. Returns a guard that must live until
/// exit. If the log dir can't be created, termdock keeps running without logs.
pub fn init(dir: &Path) -> Option<WorkerGuard> {
    // The appender prunes old files on start and complains if the dir is missing.
    if let Err(err) = std::fs::create_dir_all(dir) {
        eprintln!(
            "termdock: logging disabled, can't create {}: {err}",
            dir.display()
        );
        return None;
    }
    let appender = match Builder::new()
        .rotation(Rotation::DAILY)
        .filename_prefix("termdock")
        .filename_suffix("log")
        .max_log_files(KEEP_LOG_FILES)
        .build(dir)
    {
        Ok(appender) => appender,
        Err(err) => {
            eprintln!(
                "termdock: logging disabled, can't use {}: {err}",
                dir.display()
            );
            return None;
        }
    };
    let (writer, guard) = tracing_appender::non_blocking(appender);
    let filter = EnvFilter::try_from_env("TERMDOCK_LOG").unwrap_or_else(|_| EnvFilter::new("info"));
    let installed = tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_writer(writer)
        .with_ansi(false)
        .try_init();
    installed.ok().map(|()| guard)
}
