//! Config sync on screen: what its dialog in the window shows. The same as the
//! output of `cliws sync`.

use serde::Serialize;

use super::{Applied, Left, Line, Options, Plan, Shell, ToolPlan, Why, apply, plan};
use crate::adapters;
use crate::paths::Paths;

/// What every CLI would get.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Page {
    pub tools: Vec<Tool>,
    /// Profiles with a config dir of their own, which isn't in here.
    pub profiles: Vec<String>,
    /// Where the commands are for: "PowerShell".
    pub shell: &'static str,
    /// There is something for Apply to do.
    pub can_apply: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Tool {
    pub name: &'static str,
    /// It isn't installed.
    pub skipped: bool,
    pub files: Vec<File>,
    /// For the user to run.
    pub commands: Vec<String>,
    pub notes: Vec<String>,
    /// Files that stay as they are, and why.
    pub left: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct File {
    pub path: String,
    pub is_new: bool,
    /// Each with "+" or "-" and its text.
    pub lines: Vec<(char, String)>,
}

/// What came of [`apply_shown`].
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Outcome {
    pub written: Vec<String>,
    pub left: Vec<String>,
    /// Where the files are as they were before.
    pub backup: Option<String>,
}

impl From<&Applied> for Outcome {
    fn from(applied: &Applied) -> Self {
        let text = |path: &std::path::PathBuf| path.display().to_string();
        Self {
            written: applied.written.iter().map(text).collect(),
            left: applied.left.iter().map(Left::message).collect(),
            backup: applied.backup.as_ref().map(text),
        }
    }
}

pub fn page(plan: &Plan) -> Page {
    let tool = |tool: &ToolPlan| Tool {
        name: adapters::get(tool.tool).display_name(),
        skipped: tool.skipped,
        files: tool
            .changes
            .iter()
            .map(|change| File {
                path: change.file.display().to_string(),
                is_new: change.is_new(),
                lines: change.lines.iter().map(Line::shown).collect(),
            })
            .collect(),
        commands: tool.commands.clone(),
        notes: tool.notes.clone(),
        left: tool.left.iter().map(Left::message).collect(),
    };
    Page {
        tools: plan.tools.iter().map(tool).collect(),
        profiles: plan.other_profiles.clone(),
        shell: Shell::here().name(),
        can_apply: plan.has_changes() || plan.new_commands().is_some(),
    }
}

/// [`apply`] for a plan that the user has looked at for a while. Only what
/// would still be the same now is written; the rest is in `left`. Also returns
/// what there is to do afterwards.
pub fn apply_shown(paths: &Paths, shown: &Plan) -> super::Result<(Applied, Option<Plan>)> {
    let mut agreed = plan(paths, &shown.options)?.unwrap_or_default();
    let mut stale = Vec::new();
    for before in &shown.tools {
        let now = agreed.tools.iter_mut().find(|now| now.tool == before.tool);
        let same = |file| {
            let changes = now.as_ref().map(|now| &now.changes[..]).unwrap_or_default();
            changes.contains(file)
        };
        stale.extend(before.changes.iter().filter(|change| !same(change)));
    }
    let shown_as = |tool| shown.tools.iter().find(|shown| shown.tool == tool);
    for now in &mut agreed.tools {
        let Some(before) = shown_as(now.tool) else {
            continue;
        };
        let all = now.changes.len();
        now.changes.retain(|change| before.changes.contains(change));
        // What is remembered goes with the file it is about.
        if now.changes.len() != all || now.ours != before.ours {
            now.ours = None;
        }
    }
    let mut applied = apply(paths, &agreed);
    applied.left.extend(stale.into_iter().map(|change| Left {
        file: change.file.clone(),
        why: Why::Changed,
    }));
    let mut next = plan(paths, &shown.options)?;
    // Those that are remembered now are still to be run.
    for now in next.iter_mut().flat_map(|next| &mut next.tools) {
        let seen = agreed.tools.iter().find(|seen| seen.tool == now.tool);
        if let Some(seen) = seen.filter(|seen| seen.ours.is_some() && !seen.commands.is_empty()) {
            now.commands.clone_from(&seen.commands);
        }
    }
    Ok((applied, next))
}

/// What the dialog starts with, or with one of its profiles.
pub fn options(profile: Option<String>) -> Options {
    Options {
        tool: None,
        profile,
    }
}

#[cfg(test)]
mod tests {
    use super::super::testing::{Home, put, text_of};
    use super::*;

    const ISSUES: &str = "[mcp_servers.issues]\ncommand = 'npx'\n";

    fn shown(home: &Home) -> Plan {
        plan(&home.paths, &options(None)).unwrap().unwrap()
    }

    #[test]
    fn the_page_has_what_the_command_prints() {
        let home = Home::with(&["claude", "gemini"]);
        home.share("Be brief.\u{1b}[31m");
        home.share_servers(ISSUES);
        let settings = home.paths.in_home(".gemini/settings.json");
        put(&settings, "{ // mine\n}");
        let page = page(&shown(&home));
        assert!(page.can_apply);
        let names: Vec<_> = page.tools.iter().map(|t| (t.name, t.skipped)).collect();
        assert_eq!(
            names,
            [
                ("Claude Code", false),
                ("GitHub Copilot CLI", true),
                ("Gemini CLI", false),
                ("Codex CLI", true),
            ]
        );
        let claude = &page.tools[0];
        assert_eq!(claude.files.len(), 1);
        assert_eq!(claude.files[0].path, home.claude_md().display().to_string());
        assert!(claude.files[0].is_new);
        let line = ('+', "Be brief.\u{fffd}[31m".to_owned());
        assert!(claude.files[0].lines.contains(&line), "{claude:?}");
        assert_eq!(claude.commands.len(), 1);
        let left = &page.tools[2].left;
        assert!(left[0].starts_with(&format!("Left as it is: {}", settings.display())));

        // In the names the page reads.
        let json = serde_json::to_value(&page).unwrap();
        assert_eq!(json["canApply"], true);
        assert_eq!(json["tools"][0]["files"][0]["isNew"], true);
        assert_eq!(json["tools"][0]["files"][0]["lines"][0][0], "+");
    }

    #[test]
    fn what_was_shown_is_written_and_then_there_is_nothing_left_to_do() {
        let home = Home::with(&["claude", "gemini"]);
        home.share("Be brief.");
        home.share_servers(ISSUES);
        let before = shown(&home);
        let (applied, next) = apply_shown(&home.paths, &before).unwrap();
        assert_eq!(applied.written.len(), 3);
        assert_eq!(applied.left, []);
        let next = page(&next.unwrap());
        assert!(!next.can_apply);
        assert!(next.tools.iter().all(|tool| tool.files.is_empty()));
        // Applying ran no command, so they stay on screen.
        assert_eq!(next.tools[0].commands, before.tools[0].commands);
        assert_eq!(shown(&home).tools[0].commands, [""; 0]);
    }

    #[test]
    fn a_file_that_changed_since_it_was_shown_isnt_written() {
        let home = Home::with(&["claude", "gemini"]);
        home.share("Be brief.");
        let before = shown(&home);
        put(&home.claude_md(), "mine\n");
        let (applied, next) = apply_shown(&home.paths, &before).unwrap();
        assert_eq!(applied.written, [home.paths.in_home(".gemini/GEMINI.md")]);
        assert_eq!(applied.left.len(), 1);
        assert_eq!(applied.left[0].file, home.claude_md());
        assert_eq!(applied.left[0].why, Why::Changed);
        assert_eq!(text_of(&home.claude_md()), "mine\n");
        // The new comparison is about the file as it is now.
        let next = page(&next.unwrap());
        assert!(next.can_apply && !next.tools[0].files[0].is_new);
    }

    #[test]
    fn a_shared_file_that_changed_since_then_isnt_written_either() {
        let home = Home::with(&["claude", "gemini"]);
        home.share("Be brief.");
        home.share_servers(ISSUES);
        let before = shown(&home);
        home.share_servers("[mcp_servers.other]\ncommand = 'x'\n");
        let (applied, next) = apply_shown(&home.paths, &before).unwrap();
        // The instructions are still the same, the servers aren't.
        let settings = home.paths.in_home(".gemini/settings.json");
        assert_eq!(applied.written.len(), 2);
        assert_eq!(applied.left.len(), 1);
        assert_eq!(applied.left[0].file, settings);
        assert!(!settings.exists());
        // Nobody saw these commands, so they aren't remembered.
        let next = page(&next.unwrap());
        assert!(next.can_apply);
        assert!(next.tools[0].commands[0].contains("other"));
        assert_eq!(shown(&home).tools[0].commands, next.tools[0].commands);
        // With a key in it nothing is written at all.
        let before = shown(&home);
        home.share("Use ghp_hunter2hunter2.");
        assert!(apply_shown(&home.paths, &before).is_err());
        assert!(!settings.exists());
    }

    #[test]
    fn without_shared_files_anymore_nothing_is_written() {
        let home = Home::new();
        home.share("Be brief.");
        let before = shown(&home);
        std::fs::remove_file(home.paths.shared_dir().join("instructions.md")).unwrap();
        let (applied, next) = apply_shown(&home.paths, &before).unwrap();
        assert_eq!((applied.written.len(), applied.left.len()), (0, 1));
        assert!(next.is_none() && !home.claude_md().exists());
    }
}
