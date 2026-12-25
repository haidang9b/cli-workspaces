//! Which MCP servers config sync wrote, and how. JSON has no place for a
//! marker, so this is what tells ours from the user's. Lives in the data dir
//! as `sync.json`. Without it, every server that is there is the user's.

use std::collections::BTreeMap;
use std::io::ErrorKind;
use std::path::Path;
use std::{fs, io};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::paths::{Paths, comparable_as_is};

/// Servers by name, each as the CLI's file has it.
pub(super) type Servers = BTreeMap<String, Value>;

#[derive(Debug, Default, Clone, PartialEq, Serialize, Deserialize)]
pub(super) struct Memory {
    /// By the file they were written to: see [`place`].
    #[serde(default)]
    pub servers: BTreeMap<String, Servers>,
}

/// How a file is called in there. Profiles can spell the same one differently.
pub(super) fn place(file: &Path) -> String {
    comparable_as_is(file).to_string_lossy().into_owned()
}

impl Memory {
    pub fn load(paths: &Paths) -> io::Result<Self> {
        match fs::read(paths.sync_file()) {
            Ok(text) => Ok(serde_json::from_slice(&text).unwrap_or_else(|_| {
                tracing::warn!("ignoring an unreadable sync.json");
                Self::default()
            })),
            Err(err) if err.kind() == ErrorKind::NotFound => Ok(Self::default()),
            Err(err) => Err(err),
        }
    }

    pub fn save(&self, paths: &Paths) -> io::Result<()> {
        fs::create_dir_all(&paths.data_dir)?;
        let file = paths.sync_file();
        let new = file.with_extension("json.tmp");
        fs::write(&new, serde_json::to_vec_pretty(self)?)?;
        fs::rename(new, file)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[cfg(windows)]
    fn a_file_is_the_same_one_however_it_is_written() {
        let one = place(Path::new(r"D:\codex-work\config.toml"));
        assert_eq!(one, place(Path::new("d:/Codex-Work/config.toml")));
    }

    #[test]
    fn a_broken_file_counts_as_none() {
        let tmp = tempfile::tempdir().unwrap();
        let paths = Paths::under(tmp.path());
        assert_eq!(Memory::load(&paths).unwrap(), Memory::default());
        let mut memory = Memory::default();
        let one = Servers::from([("a".to_owned(), Value::from(1))]);
        memory
            .servers
            .insert(place(Path::new("x/settings.json")), one);
        memory.save(&paths).unwrap();
        assert_eq!(Memory::load(&paths).unwrap(), memory);
        fs::write(paths.sync_file(), "{\"servers\": [").unwrap();
        assert_eq!(Memory::load(&paths).unwrap(), Memory::default());
    }
}
