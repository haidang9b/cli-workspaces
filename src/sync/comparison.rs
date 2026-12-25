//! Config sync on screen: what its dialog in the window shows. The same as the
//! output of `cliws sync`.

use serde::Serialize;

use super::{
    Applied, Change, Commands, Left, Line, Options, Plan, Shell, ToolPlan, Why, apply, plan,
};
use crate::adapters;
use crate::paths::Paths;

/// What every CLI would get.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Comparison {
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
    /// For the user to run: those that weren't shown before.
    pub commands: Commands,
    /// All of them, for a user who didn't run those from before.
    pub all_commands: Commands,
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

pub fn comparison(plan: &Plan) -> Comparison {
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
        all_commands: tool.all_commands.clone(),
        notes: tool.notes.clone(),
        left: tool.left.iter().map(Left::message).collect(),
    };
    Comparison {
        tools: plan.tools.iter().map(tool).collect(),
        profiles: plan.other_profiles.clone(),
        shell: Shell::here().name(),
        can_apply: plan.has_changes() || plan.new_commands().is_some(),
    }
}

/// [`apply`] for a plan that the user has looked at for a while. Only what
/// would still be the same now is written; the rest is in `left`.
pub fn apply_shown(paths: &Paths, shown: &Plan) -> super::Result<Applied> {
    let mut agreed = plan(paths, &shown.options)?.unwrap_or_default();
    let mut stale = Vec::new();
    for before in &shown.tools {
        let now = agreed.tools.iter().find(|now| now.tool == before.tool);
        let now = now.map(|now| &now.changes[..]).unwrap_or_default();
        stale.extend(
            before
                .changes
                .iter()
                .filter(|&change| !now.contains(change)),
        );
    }
    for now in &mut agreed.tools {
        let before = shown.tools.iter().find(|shown| shown.tool == now.tool);
        let (changes, ours) = match before {
            Some(before) => (&before.changes[..], &before.ours),
            None => (&[][..], &None),
        };
        // What is remembered about a file goes with what is written there.
        let remembered = now.ours.as_ref().map(|(file, _)| file);
        let is_kept = |change: &Change| changes.contains(change);
        let is_dropped = |change: &Change| Some(&change.file) == remembered && !is_kept(change);
        if now.ours != *ours || now.changes.iter().any(is_dropped) {
            now.ours = None;
        }
        now.changes.retain(is_kept);
    }
    let mut applied = apply(paths, &agreed);
    applied.left.extend(stale.into_iter().map(|change| Left {
        file: change.file.clone(),
        why: Why::Changed,
    }));
    Ok(applied)
}

/// What the dialog starts with, or with one of its profiles.
pub fn options(profile: Option<String>) -> Options {
    Options {
        tool: None,
        profile,
        only_new_commands: true,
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

    fn now(home: &Home) -> Comparison {
        comparison(&shown(home))
    }

    #[test]
    fn it_has_everything_the_plan_has() {
        let home = Home::with(&["claude", "gemini"]);
        home.share("Be brief.\u{1b}[31m");
        home.share_servers(ISSUES);
        let settings = home.paths.in_home(".gemini/settings.json");
        put(&settings, "{ // mine\n}");
        put(
            &home.paths.config_file(),
            "[profiles.work]\ntool = 'codex'\nconfig_dir = 'x'\n",
        );
        let all = now(&home);
        assert!(all.can_apply);
        let names: Vec<_> = all.tools.iter().map(|t| (t.name, t.skipped)).collect();
        assert_eq!(
            names,
            [
                ("Claude Code", false),
                ("GitHub Copilot CLI", true),
                ("Gemini CLI", false),
                ("Codex CLI", true),
            ]
        );
        assert_eq!(all.profiles, ["work"]);
        assert_eq!(all.shell, Shell::here().name());
        let claude = &all.tools[0];
        assert_eq!(claude.files.len(), 1);
        assert_eq!(claude.files[0].path, home.claude_md().display().to_string());
        assert!(claude.files[0].is_new);
        let line = ('+', "Be brief.\u{fffd}[31m".to_owned());
        assert!(claude.files[0].lines.contains(&line), "{claude:?}");
        let left = &all.tools[2].left;
        assert!(left[0].starts_with(&format!("Left as it is: {}", settings.display())));

        // In the names the page reads.
        let json = serde_json::to_value(&all).unwrap();
        assert_eq!(json["canApply"], true);
        let claude = &json["tools"][0];
        assert_eq!(claude["files"][0]["isNew"], true);
        assert_eq!(claude["files"][0]["lines"][0][0], "+");
        assert!(claude["commands"]["lines"][0].is_string());
        assert_eq!(claude["allCommands"], claude["commands"]);

        // The user's own server with the same name.
        put(&settings, "{\"mcpServers\": {\"issues\": {}}}");
        let notes = &now(&home).tools[2].notes;
        assert!(notes[0].contains("isn't from config sync"), "{notes:?}");
    }

    #[test]
    fn what_was_shown_is_written_and_then_there_is_nothing_left_to_do() {
        let home = Home::with(&["claude", "gemini"]);
        home.share("Be brief.");
        home.share_servers(ISSUES);
        let applied = apply_shown(&home.paths, &shown(&home)).unwrap();
        assert_eq!(applied.written.len(), 3);
        assert_eq!(applied.left, []);
        let after = now(&home);
        assert!(!after.can_apply);
        assert!(after.tools.iter().all(|tool| tool.files.is_empty()));
    }

    #[test]
    fn commands_shown_before_can_still_be_seen_with_what_they_do_besides() {
        let home = Home::new();
        home.share_servers("[mcp_servers.docs]\nurl = 'https://x.example'\n");
        let see = || {
            let first = now(&home).tools.remove(0);
            assert_eq!(first.commands.lines.len(), 1);
            assert_eq!(first.all_commands, first.commands);
            apply_shown(&home.paths, &shown(&home)).unwrap();
            let after = now(&home);
            assert!(!after.can_apply);
            assert_eq!(after.tools[0].commands, Commands::default());
            assert_eq!(after.tools[0].all_commands, first.commands);
            first.commands
        };
        see();
        home.share_servers("");
        assert!(see().notes[0].contains("sign-in"));
    }

    #[test]
    fn a_file_that_changed_since_it_was_shown_isnt_written() {
        let home = Home::with(&["claude", "gemini"]);
        home.share("Be brief.");
        let before = shown(&home);
        put(&home.claude_md(), "mine\n");
        let applied = apply_shown(&home.paths, &before).unwrap();
        assert_eq!(applied.written, [home.paths.in_home(".gemini/GEMINI.md")]);
        assert_eq!(applied.left.len(), 1);
        assert_eq!(applied.left[0].file, home.claude_md());
        assert_eq!(applied.left[0].why, Why::Changed);
        assert_eq!(text_of(&home.claude_md()), "mine\n");
    }

    #[test]
    fn a_shared_file_that_changed_since_then_isnt_written_either() {
        let home = Home::with(&["claude", "gemini"]);
        home.share("Be brief.");
        home.share_servers(ISSUES);
        let before = shown(&home);
        home.share_servers("[mcp_servers.other]\ncommand = 'x'\n");
        let applied = apply_shown(&home.paths, &before).unwrap();
        // The instructions are still the same, the servers aren't.
        let settings = home.paths.in_home(".gemini/settings.json");
        assert_eq!(applied.written.len(), 2);
        assert_eq!(applied.left.len(), 1);
        assert_eq!(applied.left[0].file, settings);
        assert!(!settings.exists());
        // Nobody saw these commands, so they aren't remembered.
        let commands = now(&home).tools.remove(0).commands.lines;
        assert!(commands[0].contains("other"), "{commands:?}");
        // With a key in it nothing is written at all.
        let before = shown(&home);
        home.share("Use ghp_hunter2hunter2.");
        assert!(apply_shown(&home.paths, &before).is_err());
        assert!(!settings.exists());
    }

    #[test]
    fn a_server_that_is_written_is_also_remembered_when_another_file_is_not() {
        let home = Home::with(&["gemini", "codex"]);
        home.share("Be brief.");
        home.share_servers(ISSUES);
        let before = shown(&home);
        home.share("Be nice.");
        let applied = apply_shown(&home.paths, &before).unwrap();
        let settings = home.paths.in_home(".gemini/settings.json");
        let config = home.paths.in_home(".codex/config.toml");
        assert_eq!(applied.written, [settings.clone(), config.clone()]);
        assert_eq!(applied.left.len(), 2);
        // So it's still ours to take out.
        home.share_servers("");
        apply_shown(&home.paths, &shown(&home)).unwrap();
        for file in [settings, config] {
            let text = text_of(&file);
            assert!(!text.contains("issues"), "{text}");
        }
    }

    #[test]
    fn a_cli_that_was_not_on_screen_is_never_written() {
        let home = Home::new();
        home.share("Be brief.");
        home.share_servers(ISSUES);
        let own = home.paths.home.join("work");
        std::fs::create_dir_all(&own).unwrap();
        let profile = |tool: &str| {
            let own = own.display();
            let text = format!("[profiles.work]\ntool = '{tool}'\nconfig_dir = '{own}'\n");
            put(&home.paths.config_file(), &text);
        };
        profile("claude");
        let options = options(Some("work".to_owned()));
        let before = plan(&home.paths, &options).unwrap().unwrap();
        profile("codex");
        let applied = apply_shown(&home.paths, &before).unwrap();
        assert_eq!((applied.written.len(), applied.left.len()), (0, 1));
        assert_eq!(std::fs::read_dir(&own).unwrap().count(), 0);
        assert!(!home.paths.sync_file().exists());
    }

    #[test]
    fn without_shared_files_anymore_nothing_is_written() {
        let home = Home::new();
        home.share("Be brief.");
        let before = shown(&home);
        std::fs::remove_file(home.paths.shared_dir().join("instructions.md")).unwrap();
        let applied = apply_shown(&home.paths, &before).unwrap();
        assert_eq!((applied.written.len(), applied.left.len()), (0, 1));
        assert!(!home.claude_md().exists());
    }
}
