//! Small, machine-written state that isn't config: when each workspace was
//! last used, for the "recent workspaces" list, and folders opened without a
//! workspace, for "recent folders". Lives in the data dir as `state.json`, so
//! `config.toml` only changes when the user changes it.
//!
//! Losing this file only loses the recent order, so read errors fall back
//! to empty and write errors are logged, never fatal.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::sync::{Mutex, PoisonError};
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

use crate::tabs::{self, RememberedTab};

#[derive(Debug, Default, Clone, PartialEq, Serialize, Deserialize)]
pub struct State {
    /// Workspace name -> last used, in seconds since the Unix epoch.
    #[serde(default)]
    pub workspace_used: BTreeMap<String, u64>,
    /// Folder opened without a workspace -> last opened, like `workspace_used`.
    /// Only the `MAX_RECENT_DIRS` most recent are kept.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub dir_used: BTreeMap<String, u64>,
    /// The window's tabs, in order: open now, or when it was closed last.
    /// One that can't be read is left out.
    #[serde(
        default,
        deserialize_with = "tabs::readable",
        skip_serializing_if = "Vec::is_empty"
    )]
    pub tabs: Vec<RememberedTab>,
}

/// How many folders opened without a workspace are remembered.
pub const MAX_RECENT_DIRS: usize = 10;

pub fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs())
}

impl State {
    /// Load `path`. Missing or unreadable state is empty state.
    pub fn load(path: &Path) -> Self {
        match fs::read_to_string(path) {
            Ok(text) => serde_json::from_str(&text).unwrap_or_else(|err| {
                tracing::warn!(path = %path.display(), %err, "ignoring unreadable state file");
                Self::default()
            }),
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => Self::default(),
            Err(err) => {
                tracing::warn!(path = %path.display(), %err, "can't read state file");
                Self::default()
            }
        }
    }

    pub fn save(&self, path: &Path) -> Result<()> {
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir).with_context(|| format!("creating {}", dir.display()))?;
        }
        let tmp = path.with_extension("json.tmp");
        fs::write(&tmp, serde_json::to_string_pretty(self)?)
            .with_context(|| format!("writing {}", tmp.display()))?;
        fs::rename(&tmp, path).with_context(|| format!("replacing {}", path.display()))
    }

    pub fn touch_workspace(&mut self, name: &str, at: u64) {
        self.workspace_used.insert(name.to_owned(), at);
    }

    pub fn rename_workspace(&mut self, old: &str, new: &str) {
        if let Some(at) = self.workspace_used.remove(old) {
            self.workspace_used.insert(new.to_owned(), at);
        }
    }

    pub fn forget_workspace(&mut self, name: &str) {
        self.workspace_used.remove(name);
    }

    /// Remember a folder opened without a workspace, forgetting the oldest
    /// when there are too many.
    pub fn touch_dir(&mut self, dir: &str, at: u64) {
        self.dir_used.insert(dir.to_owned(), at);
        while self.dir_used.len() > MAX_RECENT_DIRS {
            let oldest = self
                .dir_used
                .iter()
                .min_by_key(|(dir, at)| (**at, std::cmp::Reverse(dir.as_str())))
                .map(|(dir, _)| dir.clone());
            match oldest {
                Some(dir) => self.dir_used.remove(&dir),
                None => break,
            };
        }
    }

    pub fn forget_dir(&mut self, dir: &str) {
        self.dir_used.remove(dir);
    }

    /// Folders opened without a workspace, most recent first, with when.
    pub fn recent_dirs(&self) -> Vec<(&str, u64)> {
        let mut dirs: Vec<(&str, u64)> = self
            .dir_used
            .iter()
            .map(|(dir, at)| (dir.as_str(), *at))
            .collect();
        dirs.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(b.0)));
        dirs
    }

    pub fn last_used(&self, name: &str) -> Option<u64> {
        self.workspace_used.get(name).copied()
    }

    /// `names` ordered most recently used first; never-used ones last, by name.
    pub fn most_recent_first<'a>(&self, names: impl IntoIterator<Item = &'a str>) -> Vec<&'a str> {
        let mut names: Vec<&str> = names.into_iter().collect();
        names.sort_by(|a, b| {
            self.last_used(b)
                .cmp(&self.last_used(a))
                .then_with(|| a.cmp(b))
        });
        names
    }
}

/// Load `state.json`, change it and save it. One at a time in this process: the window
/// starts several sessions at once, and each records its workspace.
pub fn update(path: &Path, change: impl FnOnce(&mut State)) -> Result<()> {
    static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());
    // It guards the file, not a value a panic could have left half done.
    let _guard = ONE_AT_A_TIME.lock().unwrap_or_else(PoisonError::into_inner);
    let mut state = State::load(path);
    change(&mut state);
    state.save(path)
}

/// "just now", "5m ago", "3h ago", "2d ago", "never".
pub fn ago(then: Option<u64>, now: u64) -> String {
    let Some(then) = then else {
        return "never".to_owned();
    };
    let secs = now.saturating_sub(then);
    match secs {
        0..60 => "just now".to_owned(),
        60..3_600 => format!("{}m ago", secs / 60),
        3_600..86_400 => format!("{}h ago", secs / 3_600),
        _ => format!("{}d ago", secs / 86_400),
    }
}

/// The same from now, for a narrow column: "now", "5m", "3h", "2d", or nothing for never.
pub fn short_ago(then: Option<u64>) -> String {
    match ago(then, now()).as_str() {
        "never" => String::new(),
        "just now" => "now".to_owned(),
        other => other.trim_end_matches(" ago").to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::launcher::Launch;
    use crate::layout::Layout;
    use crate::tabs::RememberedPane;

    #[test]
    fn orders_recent_first_and_never_used_last() {
        let mut state = State::default();
        state.touch_workspace("old", 100);
        state.touch_workspace("new", 200);
        let order = state.most_recent_first(["zeta", "old", "alpha", "new"]);
        assert_eq!(order, ["new", "old", "alpha", "zeta"]);
    }

    #[test]
    fn rename_and_forget_follow_the_workspace() {
        let mut state = State::default();
        state.touch_workspace("a", 5);
        state.rename_workspace("a", "b");
        assert_eq!(state.last_used("a"), None);
        assert_eq!(state.last_used("b"), Some(5));
        state.forget_workspace("b");
        assert!(state.workspace_used.is_empty());
    }

    #[test]
    fn recent_dirs_are_newest_first_and_capped() {
        let mut state = State::default();
        for i in 0..(MAX_RECENT_DIRS as u64 + 3) {
            state.touch_dir(&format!("D:/dir{i:02}"), 100 + i);
        }
        let dirs = state.recent_dirs();
        assert_eq!(dirs.len(), MAX_RECENT_DIRS);
        assert_eq!(dirs[0].0, format!("D:/dir{:02}", MAX_RECENT_DIRS + 2));
        assert!(
            !state.dir_used.contains_key("D:/dir00"),
            "oldest went first"
        );
        state.touch_dir("D:/dir05", 1_000);
        assert_eq!(state.recent_dirs()[0], ("D:/dir05", 1_000));
        state.forget_dir("D:/dir05");
        assert_eq!(state.recent_dirs().len(), MAX_RECENT_DIRS - 1);
    }

    #[test]
    fn save_load_round_trip_and_corrupt_file_is_empty() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("data").join("state.json");
        assert_eq!(State::load(&path), State::default());

        let mut state = State::default();
        state.touch_workspace("api", 42);
        state.save(&path).unwrap();
        assert_eq!(State::load(&path), state);

        fs::write(&path, "{ not json").unwrap();
        assert_eq!(State::load(&path), State::default());
    }

    /// Two tabs as the window writes them: one split and named, one in front.
    const TWO_TABS: &str = r#"{
      "workspace_used": { "api": 42 },
      "tabs": [
        {
          "dir": "D:/code/api",
          "workspace": "api",
          "name": "review",
          "layout": "columns",
          "panes": [
            { "launch": { "kind": "tool", "tool": "claude", "profile": "work" }, "name": "reviewer" },
            { "launch": { "kind": "shell" } }
          ]
        },
        { "dir": "D:/docs", "layout": "single", "panes": [{}], "front": true }
      ]
    }"#;

    #[test]
    fn the_windows_tabs_survive_saving_and_loading() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("state.json");
        fs::write(&path, TWO_TABS).unwrap();
        State::load(&path).save(&path).unwrap();

        let tabs = State::load(&path).tabs;
        assert_eq!(tabs.len(), 2);
        let (first, second) = (&tabs[0], &tabs[1]);
        assert_eq!(first.dir, "D:/code/api");
        assert_eq!(first.workspace.as_deref(), Some("api"));
        assert_eq!(first.name, "review");
        assert_eq!(first.layout, Layout::Columns);
        let ran: Vec<_> = first
            .panes
            .iter()
            .map(|pane| (pane.launch.as_ref().map(Launch::label), &*pane.name))
            .collect();
        assert_eq!(
            ran,
            [
                (Some("claude:work".to_owned()), "reviewer"),
                (Some("shell".to_owned()), "")
            ]
        );
        assert_eq!(second.dir, "D:/docs");
        assert_eq!(second.workspace, None);
        assert_eq!(second.panes, [RememberedPane::default()], "it was empty");
        assert_eq!((first.front, second.front), (false, true));
    }

    #[test]
    fn tabs_that_cant_be_read_cost_nothing_else() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("state.json");
        // From a newer version, say: something this one can't start, and a layout it doesn't know.
        let newer = r#"{
          "workspace_used": { "api": 42 },
          "tabs": [
            { "dir": "D:/a", "layout": "single", "panes": [{ "launch": { "kind": "rocket" } }] },
            { "dir": "D:/b", "layout": "spiral", "panes": [] },
            { "dir": "D:/c", "layout": "single", "panes": [{ "launch": { "kind": "shell" } }] }
          ]
        }"#;
        for (text, readable) in [
            (newer, vec!["D:/c"]),
            (
                r#"{ "workspace_used": { "api": 42 }, "tabs": "none" }"#,
                vec![],
            ),
            (
                r#"{ "workspace_used": { "api": 42 }, "tabs": null }"#,
                vec![],
            ),
        ] {
            fs::write(&path, text).unwrap();
            let state = State::load(&path);
            assert_eq!(state.last_used("api"), Some(42), "{text}");
            let dirs: Vec<&str> = state.tabs.iter().map(|tab| &*tab.dir).collect();
            assert_eq!(dirs, readable, "{text}");
        }
    }

    #[test]
    fn what_a_program_says_is_never_saved() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("state.json");
        // Everything the window could know about a tab, sent by mistake.
        let sent = r#"{ "tabs": [{
          "dir": "D:/a", "layout": "single", "title": "Fix the login test", "programTitle": "Fix the login test",
          "panes": [{ "launch": { "kind": "shell" }, "title": "Fix the login test", "screen": "Fix the login test" }]
        }] }"#;
        fs::write(&path, sent).unwrap();
        let state = State::load(&path);
        assert_eq!(state.tabs.len(), 1);
        state.save(&path).unwrap();
        let saved = fs::read_to_string(&path).unwrap();
        assert!(saved.contains("D:/a"), "{saved}");
        assert!(!saved.contains("login"), "{saved}");
    }

    #[test]
    fn changes_at_the_same_moment_all_count() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("state.json");
        std::thread::scope(|scope| {
            for i in 0..8 {
                let path = &path;
                scope.spawn(move || {
                    let name = format!("ws{i}");
                    for at in 1..=20 {
                        update(path, |state| state.touch_workspace(&name, at)).unwrap();
                    }
                });
            }
        });
        let state = State::load(&path);
        let last: Vec<_> = state.workspace_used.values().collect();
        assert_eq!(last, [&20; 8]);
    }

    #[test]
    fn ago_is_human_readable() {
        assert_eq!(ago(None, 1_000), "never");
        assert_eq!(ago(Some(1_000), 1_030), "just now");
        assert_eq!(ago(Some(0), 300), "5m ago");
        assert_eq!(ago(Some(0), 3 * 3_600), "3h ago");
        assert_eq!(ago(Some(0), 2 * 86_400 + 5), "2d ago");
        assert_eq!(ago(Some(500), 100), "just now", "clock going backwards");
    }
}
