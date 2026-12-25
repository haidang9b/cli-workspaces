//! A copy of every file before config sync changes it. Each run that changes
//! something has a directory of its own, named after the time (UTC).

use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use time::OffsetDateTime;

use super::{Result, io_at};
use crate::adapters::ToolId;
use crate::paths::Paths;

/// How many runs are kept. A copy may hold a key that the user typed into that
/// file, so they don't pile up.
const KEEP: usize = 10;

pub(super) struct Backup {
    all: PathBuf,
    /// This run's, made with its first copy.
    dir: Option<PathBuf>,
}

impl Backup {
    pub fn new(paths: &Paths) -> Self {
        Self {
            all: paths.backups_dir(),
            dir: None,
        }
    }

    /// Copy `file`, and return the directory of this run.
    pub fn copy(&mut self, tool: ToolId, file: &Path) -> Result<PathBuf> {
        let run = match &self.dir {
            Some(dir) => dir.clone(),
            None => new_run(&self.all)?,
        };
        let dir = run.join(tool.as_str());
        let copy = dir.join(file.file_name().unwrap_or_default());
        let copied = fs::create_dir_all(&dir).and_then(|()| fs::copy(file, &copy));
        if let Err(err) = copied {
            if self.dir.is_none() {
                // Without a copy in it, it isn't a backup. We made it just now.
                let _ = fs::remove_dir_all(&run);
            }
            return Err(io_at(&copy)(err));
        }
        self.dir = Some(run.clone());
        Ok(run)
    }

    /// Delete the oldest ones, and say where this run's is.
    pub fn finish(self) -> Option<PathBuf> {
        let dir = self.dir?;
        let runs = runs(&self.all);
        // Never this run's, also when the clock went back.
        for old in runs.iter().rev().skip(KEEP).filter(|old| **old != dir) {
            if let Err(err) = fs::remove_dir_all(old) {
                tracing::warn!(%err, "can't delete an old backup");
            }
        }
        Some(dir)
    }
}

fn new_run(all: &Path) -> Result<PathBuf> {
    fs::create_dir_all(all).map_err(io_at(all))?;
    let now = OffsetDateTime::now_utc();
    let name = format!(
        "{}-{:02}-{:02}T{:02}-{:02}-{:02}Z",
        now.year(),
        u8::from(now.month()),
        now.day(),
        now.hour(),
        now.minute(),
        now.second()
    );
    let mut dir = all.join(&name);
    let mut number = 1;
    loop {
        match fs::create_dir(&dir) {
            Ok(()) => return Ok(dir),
            // Another run in the same second.
            Err(err) if err.kind() == ErrorKind::AlreadyExists => {
                number += 1;
                dir = all.join(format!("{name}-{number}"));
            }
            Err(err) => return Err(io_at(&dir)(err)),
        }
    }
}

/// The directories that `new_run` made, the oldest first. Not a link: what it
/// leads to isn't ours.
fn runs(all: &Path) -> Vec<PathBuf> {
    let mut runs: Vec<PathBuf> = fs::read_dir(all)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir()))
        .filter(|entry| entry.file_name().to_str().is_some_and(is_run))
        .map(|entry| entry.path())
        .collect();
    runs.sort();
    runs
}

fn is_run(name: &str) -> bool {
    const SHAPE: &str = "0000-00-00T00-00-00Z";
    let Some((time, number)) = name.split_at_checked(SHAPE.len()) else {
        return false;
    };
    let digits = |text: &str| !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit());
    let mut shaped = time.bytes().zip(SHAPE.bytes());
    shaped.all(|(is, shape)| is == shape || (shape == b'0' && is.is_ascii_digit()))
        && (number.is_empty() || number.strip_prefix('-').is_some_and(digits))
}
