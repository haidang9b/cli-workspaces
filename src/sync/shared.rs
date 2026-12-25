//! The shared files: what the user writes once for every CLI.

use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use super::{Result, SyncError, io_at, markdown, secrets};
use crate::config;
use crate::paths::Paths;

pub(super) fn instructions_file(paths: &Paths) -> PathBuf {
    paths.shared_dir().join("instructions.md")
}

/// The user's instructions, or `None` when that file isn't there. One with a
/// key in it is refused.
pub(super) fn instructions(paths: &Paths) -> Result<Option<String>> {
    let file = instructions_file(paths);
    let text = super::read(&file).map_err(|reason| SyncError::Unusable {
        path: file.clone(),
        reason,
    })?;
    let Some(text) = text else {
        return Ok(None);
    };
    refuse_secrets(&file, &text)?;
    let text = text.trim_start_matches('\u{feff}');
    match markdown::marker_line(text) {
        Some(line) => Err(SyncError::Marker { path: file, line }),
        None => Ok(Some(text.to_owned())),
    }
}

fn refuse_secrets(file: &Path, text: &str) -> Result<()> {
    let found = text
        .lines()
        .zip(1..)
        .find_map(|(line, number)| Some((number, secrets::find(line)?)));
    match found {
        Some((line, secret)) => Err(SyncError::Secret {
            path: file.to_owned(),
            line,
            shown: config::redact(secret),
        }),
        None => Ok(()),
    }
}

/// Make the shared files that aren't there. Returns each, and whether it is new.
pub fn init(paths: &Paths) -> Result<Vec<(PathBuf, bool)>> {
    let dir = paths.shared_dir();
    fs::create_dir_all(&dir).map_err(io_at(&dir))?;
    let file = instructions_file(paths);
    // Never one that is there, also when it was made just now.
    let new = match fs::File::create_new(&file) {
        Ok(_) => true,
        Err(err) if err.kind() == ErrorKind::AlreadyExists => false,
        Err(err) => return Err(io_at(&file)(err)),
    };
    Ok(vec![(file, new)])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn paths() -> (tempfile::TempDir, Paths) {
        let tmp = tempfile::tempdir().unwrap();
        let paths = Paths::under(tmp.path());
        (tmp, paths)
    }

    fn write(paths: &Paths, bytes: impl AsRef<[u8]>) -> PathBuf {
        let file = paths.config_dir.join("shared").join("instructions.md");
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(&file, bytes).unwrap();
        file
    }

    #[test]
    fn init_makes_an_empty_file_once_and_never_changes_it() {
        let (_tmp, paths) = paths();
        let file = paths.config_dir.join("shared").join("instructions.md");
        assert_eq!(init(&paths).unwrap(), [(file.clone(), true)]);
        assert_eq!(fs::read(&file).unwrap(), b"");

        fs::write(&file, "Be brief.").unwrap();
        assert_eq!(init(&paths).unwrap(), [(file.clone(), false)]);
        assert_eq!(fs::read(&file).unwrap(), b"Be brief.");
    }

    #[test]
    fn a_missing_file_is_not_an_empty_one() {
        let (_tmp, paths) = paths();
        assert_eq!(instructions(&paths).unwrap(), None);
        write(&paths, "");
        assert_eq!(instructions(&paths).unwrap().as_deref(), Some(""));
        write(&paths, b"\xef\xbb\xbfXin ch\xc3\xa0o\r\n");
        assert_eq!(
            instructions(&paths).unwrap().as_deref(),
            Some("Xin ch\u{e0}o\r\n")
        );
    }

    #[test]
    fn a_file_that_is_not_utf8_is_refused_without_quoting_it() {
        let (_tmp, paths) = paths();
        write(&paths, b"caf\xe9 hunter2");
        let message = instructions(&paths).unwrap_err().to_string();
        assert!(
            message.contains("instructions.md") && message.contains("UTF-8"),
            "{message}"
        );
        assert!(!message.contains("hunter2"), "{message}");
    }

    #[test]
    fn a_key_is_refused_with_its_line_and_4_characters_of_it() {
        let (_tmp, paths) = paths();
        for (line, shown, hidden) in [
            ("Use ghp_hunter2hunter2 for GitHub.", "ghp_...", "hunter"),
            ("(`sk-ant-hunter2hunter2`)", "sk-a...", "hunter"),
            (
                "https://x.example/?key=AIzaHunter2Hunter2",
                "AIza...",
                "Hunter",
            ),
            ("export DEPLOY_TOKEN=hunter2hunter2", "DEPL...", "hunter"),
            ("db_password = \"hunter2x\"", "db_p...", "hunter"),
        ] {
            write(&paths, format!("# Rules\n\n{line}\nBe brief.\n"));
            let message = instructions(&paths).unwrap_err().to_string();
            assert!(message.contains("instructions.md, line 3"), "{message}");
            assert!(message.contains(shown), "{message}");
            assert!(
                message.contains("name an environment variable"),
                "{message}"
            );
            assert!(!message.contains(hidden), "{message}");
        }
    }
}
