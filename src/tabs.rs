//! The window's tabs, remembered from one run to the next in `state.json`, and
//! what can be brought back of them. Nothing here opens or starts anything:
//! the window offers the tabs, and the user clicks.
//!
//! What a program said it was doing (its terminal title) has no place in these
//! types, because it can quote a conversation.

use std::path::Path;

use serde::{Deserialize, Deserializer, Serialize};

use crate::adapters::{self, ToolId};
use crate::config::Config;
use crate::launcher::Launch;
use crate::layout::Layout;
use crate::paths::comparable;

/// A tab of the window that was open.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct RememberedTab {
    /// The directory it was opened in.
    pub dir: String,
    /// The workspace it was opened in, if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub workspace: Option<String>,
    /// The name the user gave it. Empty: none.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
    #[serde(default)]
    pub layout: Layout,
    /// In the order of the layout: left to right, then top to bottom.
    #[serde(default)]
    pub panes: Vec<RememberedPane>,
    /// Whether it was the tab in front.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub front: bool,
}

/// One pane of a [`RememberedTab`].
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct RememberedPane {
    /// What ran in it. `None`: it was empty.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub launch: Option<Launch>,
    /// The name the user gave it. Empty: none.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
}

/// For `state.json`: the tabs of a list that can be read. A newer version may have written
/// something this one doesn't know, and that must not cost the rest of the file.
pub(crate) fn readable<'de, D: Deserializer<'de>>(from: D) -> Result<Vec<RememberedTab>, D::Error> {
    let serde_json::Value::Array(tabs) = serde_json::Value::deserialize(from)? else {
        return Ok(Vec::new());
    };
    Ok(tabs
        .into_iter()
        .filter_map(|tab| match serde_json::from_value(tab) {
            Ok(tab) => Some(tab),
            Err(err) => {
                tracing::warn!(%err, "ignoring a remembered tab that can't be read");
                None
            }
        })
        .collect())
}

/// What is left of the remembered tabs: those that can come back, and those whose
/// directory is gone.
#[derive(Debug, Default, PartialEq, Serialize)]
pub struct Returning {
    pub tabs: Vec<ReturningTab>,
    pub missing: Vec<RememberedTab>,
}

/// A remembered tab as it comes back.
#[derive(Debug, PartialEq, Serialize)]
pub struct ReturningTab {
    pub dir: String,
    /// The workspace it belongs to now.
    pub workspace: Option<String>,
    pub name: String,
    pub layout: Layout,
    /// One for each pane of `layout`.
    pub panes: Vec<ReturningPane>,
    pub front: bool,
}

#[derive(Debug, Default, PartialEq, Serialize)]
pub struct ReturningPane {
    pub name: String,
    /// What starts in it when the user asks for the tabs: only ever a shell.
    pub start: Option<Launch>,
    /// It comes back empty, and this is first in its list: the CLI it ran.
    pub first: Option<Launch>,
    /// It ran a CLI with this profile, which is gone.
    pub gone: Option<String>,
    /// It ran this CLI, so going on with one of its saved sessions is offered
    /// before anything else. Not when it can't resume any.
    pub resume: Option<ToolId>,
}

/// What can be brought back of `tabs`, as things are now. It starts nothing.
pub fn returning(config: &Config, tabs: Vec<RememberedTab>) -> Returning {
    let (tabs, missing): (Vec<_>, Vec<_>) = tabs
        .into_iter()
        .partition(|tab| Path::new(&tab.dir).is_dir());
    let tabs = tabs
        .into_iter()
        .map(|mut tab| {
            tab.panes
                .resize_with(tab.layout.pane_count(), RememberedPane::default);
            ReturningTab {
                workspace: workspace_of(config, &tab),
                panes: tab
                    .panes
                    .into_iter()
                    .map(|pane| returning_pane(config, pane))
                    .collect(),
                dir: tab.dir,
                name: tab.name,
                layout: tab.layout,
                front: tab.front,
            }
        })
        .collect();
    Returning { tabs, missing }
}

/// The workspace a tab belongs to now: the one it was opened in, if that's still in the same
/// directory, else one that is. The directory counts: the workspace may have been renamed,
/// removed, or pointed somewhere else.
fn workspace_of(config: &Config, tab: &RememberedTab) -> Option<String> {
    let dir = comparable(Path::new(&tab.dir));
    let mut there = config
        .workspaces
        .iter()
        .filter(|(_, workspace)| comparable(&workspace.dir) == dir)
        .map(|(name, _)| name)
        .peekable();
    let first = there.peek().copied();
    there
        .find(|name| tab.workspace.as_ref() == Some(name))
        .or(first)
        .cloned()
}

/// A shell starts again. Anything else waits: starting a CLI begins a new conversation, and
/// that is the user's to choose.
fn returning_pane(config: &Config, pane: RememberedPane) -> ReturningPane {
    let resume = match pane.launch {
        Some(Launch::Tool { tool, .. }) => {
            adapters::get(tool).resumes_saved_sessions().then_some(tool)
        }
        _ => None,
    };
    let mut back = ReturningPane {
        name: pane.name,
        resume,
        ..ReturningPane::default()
    };
    match pane.launch {
        Some(Launch::Shell) => back.start = Some(Launch::Shell),
        Some(Launch::Tool {
            tool,
            profile: Some(profile),
        }) if config.profiles.get(&profile).is_none_or(|p| p.tool != tool) => {
            back.gone = Some(profile);
        }
        other => back.first = other,
    }
    back
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tab(dir: &Path, layout: Layout, launches: &[&str]) -> RememberedTab {
        RememberedTab {
            dir: dir.display().to_string(),
            layout,
            panes: launches
                .iter()
                .map(|launch| RememberedPane {
                    launch: launch.parse().ok(),
                    ..RememberedPane::default()
                })
                .collect(),
            ..RememberedTab::default()
        }
    }

    fn config(text: &str) -> Config {
        toml::from_str(text).unwrap()
    }

    /// What starts in each pane, and what is first in the list of each empty one.
    fn panes(returning: &Returning) -> Vec<(Option<String>, Option<String>)> {
        let label = |launch: &Option<Launch>| launch.as_ref().map(Launch::label);
        returning.tabs[0]
            .panes
            .iter()
            .map(|pane| (label(&pane.start), label(&pane.first)))
            .collect()
    }

    #[test]
    fn a_shell_starts_and_a_cli_waits_first_in_its_list() {
        let dir = tempfile::tempdir().unwrap();
        let config = config("[profiles.work]\ntool = \"claude\"\n");
        let mut ran = tab(
            dir.path(),
            Layout::Grid,
            &["shell", "claude", "claude:work", "(empty)"],
        );
        ran.name = "review".to_owned();
        ran.front = true;
        ran.panes[1].name = "reviewer".to_owned();

        let back = returning(&config, vec![ran]);
        assert_eq!(back.missing, []);
        assert_eq!(
            panes(&back),
            [
                (Some("shell".to_owned()), None),
                (None, Some("claude".to_owned())),
                (None, Some("claude:work".to_owned())),
                (None, None),
            ]
        );
        let tab = &back.tabs[0];
        assert_eq!(
            (&*tab.name, tab.layout, tab.front),
            ("review", Layout::Grid, true)
        );
        assert_eq!(tab.panes[1].name, "reviewer");
        assert!(tab.panes.iter().all(|pane| pane.gone.is_none()));
    }

    #[test]
    fn a_pane_that_ran_a_cli_offers_its_saved_sessions_if_it_can_resume_one() {
        let dir = tempfile::tempdir().unwrap();
        let config = config("[profiles.work]\ntool = \"claude\"\n");
        let offered = |launches: [&str; 4]| -> Vec<Option<ToolId>> {
            let back = returning(&config, vec![tab(dir.path(), Layout::Grid, &launches)]);
            back.tabs[0].panes.iter().map(|pane| pane.resume).collect()
        };
        // Copilot's are only listed.
        assert_eq!(
            offered(["claude", "claude:work", "gemini", "copilot"]),
            [
                Some(ToolId::Claude),
                Some(ToolId::Claude),
                Some(ToolId::Gemini),
                None,
            ]
        );
        // A profile that is gone may have used the CLI's usual place.
        assert_eq!(
            offered(["claude:gone", "shell", "run:dev", "(empty)"]),
            [Some(ToolId::Claude), None, None, None]
        );
    }

    #[test]
    fn a_saved_command_waits_first_in_its_list() {
        let dir = tempfile::tempdir().unwrap();
        let ran = tab(dir.path(), Layout::Columns, &["run:dev", "shell"]);
        assert_eq!(
            panes(&returning(&config(""), vec![ran])),
            [
                (None, Some("run:dev".to_owned())),
                (Some("shell".to_owned()), None),
            ]
        );
    }

    #[test]
    fn a_pane_whose_profile_is_gone_comes_back_empty_and_says_so() {
        let dir = tempfile::tempdir().unwrap();
        // `home` is there, but by now it's a profile of another CLI.
        let config = config("[profiles.home]\ntool = \"gemini\"\n");
        let ran = tab(
            dir.path(),
            Layout::MainSide,
            &["claude:work", "claude:home", "shell"],
        );
        let back = returning(&config, vec![ran]);
        assert_eq!(
            panes(&back),
            [(None, None), (None, None), (Some("shell".to_owned()), None)]
        );
        let gone: Vec<_> = back.tabs[0]
            .panes
            .iter()
            .map(|p| p.gone.as_deref())
            .collect();
        assert_eq!(gone, [Some("work"), Some("home"), None]);
    }

    #[test]
    fn a_tab_whose_directory_is_gone_is_set_aside() {
        let dir = tempfile::tempdir().unwrap();
        let gone = tab(&dir.path().join("gone"), Layout::Single, &["shell"]);
        let there = tab(dir.path(), Layout::Single, &["shell"]);
        let back = returning(&Config::default(), vec![gone.clone(), there.clone()]);
        assert_eq!(back.missing, [gone]);
        let dirs: Vec<_> = back.tabs.iter().map(|tab| &*tab.dir).collect();
        assert_eq!(dirs, [there.dir]);
    }

    #[test]
    fn a_tab_finds_its_workspace_again() {
        let root = tempfile::tempdir().unwrap();
        let [api, docs, other] = ["api", "docs", "other"].map(|name| root.path().join(name));
        for dir in [&api, &docs, &other] {
            std::fs::create_dir(dir).unwrap();
        }
        // Two workspaces share `api`; `moved` points somewhere else by now.
        let workspace =
            |name: &str, dir: &Path| format!("[workspaces.{name}]\ndir = '{}'\n", dir.display());
        let config = config(
            &[
                workspace("api", &api),
                workspace("api-review", &api),
                workspace("moved", &other),
                workspace("new-name", &docs),
            ]
            .concat(),
        );
        let opened_in = |name: &str, dir: &Path| {
            let mut tab = tab(dir, Layout::Single, &["shell"]);
            tab.workspace = Some(name.to_owned());
            returning(&config, vec![tab]).tabs[0].workspace.clone()
        };
        assert_eq!(opened_in("api-review", &api).as_deref(), Some("api-review"));
        assert_eq!(opened_in("old-name", &docs).as_deref(), Some("new-name"));
        assert_eq!(
            opened_in("moved", root.path()),
            None,
            "the directory counts"
        );
    }

    #[test]
    fn a_tab_has_the_panes_of_its_layout() {
        let dir = tempfile::tempdir().unwrap();
        let count = |layout, launches: &[&str]| {
            let back = returning(&Config::default(), vec![tab(dir.path(), layout, launches)]);
            back.tabs[0].panes.len()
        };
        assert_eq!(count(Layout::Columns, &["shell"]), 2);
        assert_eq!(count(Layout::Single, &["shell", "shell"]), 1);
        assert_eq!(count(Layout::Single, &[]), 1);
    }
}
