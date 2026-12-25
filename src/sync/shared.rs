//! The shared files: what the user writes once for every CLI.

use std::fs;
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};

use super::servers::{self, Server};
use super::{Result, SyncError, io_at, markdown, secrets};
use crate::config;
use crate::paths::Paths;

pub(super) fn instructions_file(paths: &Paths) -> PathBuf {
    paths.shared_dir().join("instructions.md")
}

fn servers_file(paths: &Paths) -> PathBuf {
    paths.shared_dir().join("mcp.toml")
}

/// The user's instructions, or `None` when that file isn't there.
pub(super) fn instructions(paths: &Paths) -> Result<Option<String>> {
    let file = instructions_file(paths);
    let Some(text) = read(&file, "")? else {
        return Ok(None);
    };
    match markdown::marker_line(&text) {
        Some(line) => Err(SyncError::Marker { path: file, line }),
        None => Ok(Some(text)),
    }
}

/// The user's MCP servers, or `None` when that file isn't there.
pub(super) fn servers(paths: &Paths) -> Result<Option<Vec<Server>>> {
    let file = servers_file(paths);
    let Some(text) = read(&file, " in `env_vars` or `bearer_token_env_var`")? else {
        return Ok(None);
    };
    servers::parse(&text).map(Some).map_err(|problem| {
        let server = problem.server.map(|name| format!("the server {name:?}: "));
        SyncError::Unusable {
            path: file,
            reason: server.unwrap_or_default() + &problem.reason,
        }
    })
}

/// The text of a shared file. One with a key in it is refused. `instead`:
/// where a variable goes in it.
fn read(file: &Path, instead: &'static str) -> Result<Option<String>> {
    let text = super::read(file).map_err(|reason| SyncError::Unusable {
        path: file.to_owned(),
        reason,
    })?;
    let Some(text) = text else {
        return Ok(None);
    };
    refuse_secrets(file, &text, instead)?;
    Ok(Some(text.trim_start_matches('\u{feff}').to_owned()))
}

fn refuse_secrets(file: &Path, text: &str, instead: &'static str) -> Result<()> {
    let found = text
        .lines()
        .zip(1..)
        .find_map(|(line, number)| Some((number, secrets::find(line)?)));
    match found {
        Some((line, secret)) => Err(SyncError::Secret {
            path: file.to_owned(),
            line,
            shown: config::redact(secret),
            instead,
        }),
        None => Ok(()),
    }
}

/// Make the shared files that aren't there. Returns each, and whether it is new.
pub fn init(paths: &Paths) -> Result<Vec<(PathBuf, bool)>> {
    let dir = paths.shared_dir();
    fs::create_dir_all(&dir).map_err(io_at(&dir))?;
    let make = |(file, text): (PathBuf, &str)| {
        // Never one that is there, also when it was made just now.
        let made = fs::File::create_new(&file).and_then(|mut new| new.write_all(text.as_bytes()));
        match made {
            Ok(()) => Ok((file, true)),
            Err(err) if err.kind() == ErrorKind::AlreadyExists => Ok((file, false)),
            Err(err) => Err(io_at(&file)(err)),
        }
    };
    [
        (instructions_file(paths), ""),
        (servers_file(paths), servers::TEMPLATE),
    ]
    .into_iter()
    .map(make)
    .collect()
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
    fn init_makes_the_missing_files_and_never_changes_one() {
        let (_tmp, paths) = paths();
        let shared = paths.config_dir.join("shared");
        let (file, mcp) = (shared.join("instructions.md"), shared.join("mcp.toml"));
        let made = init(&paths).unwrap();
        assert_eq!(made, [(file.clone(), true), (mcp.clone(), true)]);
        assert_eq!(fs::read(&file).unwrap(), b"");
        assert!(fs::read_to_string(&mcp).unwrap().contains("#[mcp_servers."));
        assert_eq!(servers(&paths).unwrap(), Some(Vec::new()));
        // Its example has nothing that is taken for a key.
        let example = fs::read_to_string(&mcp).unwrap().replace("\n#", "\n");
        let example = example.replace("\n ", "\n# ");
        fs::write(&mcp, example).unwrap();
        assert_eq!(servers(&paths).unwrap().unwrap().len(), 2);

        fs::write(&file, "Be brief.").unwrap();
        fs::remove_file(&mcp).unwrap();
        let made = init(&paths).unwrap();
        assert_eq!(made, [(file.clone(), false), (mcp, true)]);
        assert_eq!(fs::read(&file).unwrap(), b"Be brief.");
    }

    #[test]
    fn a_server_that_cannot_be_used_is_named_with_the_file() {
        let (_tmp, paths) = paths();
        assert_eq!(servers(&paths).unwrap(), None);
        let file = write(&paths, "").with_file_name("mcp.toml");
        fs::write(&file, "[mcp_servers.x]\n").unwrap();
        let message = servers(&paths).unwrap_err().to_string();
        assert!(
            message.contains("mcp.toml: the server \"x\": it needs"),
            "{message}"
        );
        fs::write(&file, "[mcp_servers.x]\nurl = 'ghp_hunter2hunter2'\n").unwrap();
        let message = servers(&paths).unwrap_err().to_string();
        assert!(
            message.contains("mcp.toml, line 2: \"ghp_...\""),
            "{message}"
        );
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
