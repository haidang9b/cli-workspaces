//! The MCP servers in a CLI's own settings file, next to the user's.

use std::path::Path;

use serde_json::Value;

use super::memory::Servers;
use super::{Change, Line, Server, json, read, toml};
use crate::adapters::{ServersFile, Syntax};

/// What config sync would do with one settings file.
#[derive(Default)]
pub(super) struct Settings {
    pub change: Option<Change>,
    pub notes: Vec<String>,
    /// The servers in it that are ours, once that is done.
    pub ours: Servers,
}

/// Compare the servers in `file` with the user's shared ones. `ours`: those
/// config sync wrote there before.
pub(super) fn compare(
    file: &Path,
    kind: &ServersFile,
    shared: &[Server],
    ours: &Servers,
) -> Result<Settings, String> {
    if shared.is_empty() && ours.is_empty() {
        return Ok(Settings::default());
    }
    let before = read(file)?;
    let mut after = before.clone().unwrap_or_default();
    let there = servers(kind, &after)?;
    let mut result = Settings::default();
    let mut lines = Vec::new();

    for server in shared {
        let name = &server.name;
        let wanted = (kind.entry)(server);
        let (now, was) = (there.get(name), ours.get(name));
        let is_new = now == Some(&wanted) && was.is_some();
        if now.is_some() && now != was && !is_new {
            result.notes.push(stays(file, name, was.is_some()));
            // Ours again once the user has put it back.
            result
                .ours
                .extend(was.map(|was| (name.clone(), was.clone())));
            continue;
        }
        if now != Some(&wanted) {
            after = put(kind, &after, name, Some(&wanted))?;
            lines.extend(now.map(|now| Line::Removed(line(kind, name, now))));
            lines.push(Line::Added(line(kind, name, &wanted)));
        }
        result.ours.insert(name.clone(), wanted);
    }
    let is_shared = |name: &String| shared.iter().any(|server| server.name == *name);
    for (name, was) in ours.iter().filter(|(name, _)| !is_shared(name)) {
        match there.get(name) {
            None => {}
            Some(now) if now == was => {
                after = put(kind, &after, name, None)?;
                lines.push(Line::Removed(line(kind, name, was)));
            }
            Some(_) => result.notes.push(format!(
                "the server {name:?} in {} was changed since config sync wrote it, so it isn't \
                 taken out",
                file.display()
            )),
        }
    }
    if !lines.is_empty() {
        result.change = Some(Change {
            file: file.to_owned(),
            lines,
            before,
            after,
        });
    }
    Ok(result)
}

fn servers(kind: &ServersFile, text: &str) -> Result<Servers, String> {
    match kind.syntax {
        Syntax::Json => json::servers(text, kind.key),
        Syntax::Toml => toml::servers(text, kind.key),
    }
}

fn put(
    kind: &ServersFile,
    text: &str,
    name: &str,
    entry: Option<&Value>,
) -> Result<String, String> {
    match kind.syntax {
        Syntax::Json => json::put(text, kind.key, name, entry),
        Syntax::Toml => toml::put(text, kind.key, name, entry),
    }
}

/// A server on one line, to show it.
fn line(kind: &ServersFile, name: &str, entry: &Value) -> String {
    match kind.syntax {
        Syntax::Json => json::line(name, entry),
        Syntax::Toml => toml::line(kind.key, name, entry),
    }
}

fn stays(file: &Path, name: &str, was_ours: bool) -> String {
    let why = if was_ours {
        "was changed since config sync wrote it"
    } else {
        "isn't from config sync"
    };
    format!(
        "the server {name:?} in {} {why}, so it stays as it is. Take it out there if config sync \
         should write it",
        file.display()
    )
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::super::testing::{Home, added, put, removed, text_of};
    use super::super::{Why, apply};
    use crate::adapters::ToolId;

    const ISSUES: &str = "[mcp_servers.issues]\ncommand = 'npx'\nargs = ['-y', 'issues']\n";
    const DOCS: &str = "[mcp_servers.docs]\nurl = 'https://x.example/mcp'\n";
    const SHOWN: &str = r#""issues": {"command":"npx","args":["-y","issues"]}"#;

    #[test]
    fn copilots_and_codexs_own_servers_stay_while_ours_come_and_go() {
        let home = Home::with(&["copilot", "codex"]);
        let copilot = home.paths.in_home(".copilot/mcp-config.json");
        let codex = home.paths.in_home(".codex/config.toml");
        let toml =
            "# mine\nmodel = 'x'\n\n[mcp_servers.mine]\ncommand = 'mine'\n\n[z]\nb = 1 # c\n";
        put(&codex, toml);
        home.share_servers(ISSUES);
        let json = "{\n  \"mcpServers\": {\n    \"mine\": {\"type\": \"local\", \"command\": \"m\"}\n  }\n}\n";
        put(&copilot, json);
        assert_eq!(home.apply().written, [copilot.clone(), codex.clone()]);
        let text = text_of(&copilot);
        assert!(
            text.contains("\"tools\"") && text.contains("\"command\": \"m\"}"),
            "{text}"
        );
        let ours = "[mcp_servers.issues]\ncommand = \"npx\"\nargs = [\"-y\", \"issues\"]\n";
        assert_eq!(text_of(&codex), format!("{toml}\n{ours}"));
        assert!(home.changes().is_empty());

        // Changed since: it's the user's now.
        let theirs = text_of(&codex).replace("npx", "bunx");
        put(&codex, &theirs);
        home.share_servers("");
        assert!(home.apply().written.contains(&copilot));
        assert_eq!(text_of(&codex), theirs);
        put(&codex, toml);

        // The user's own with a shared name.
        home.share_servers("[mcp_servers.mine]\ncommand = 'other'\n");
        let notes = notes(&home);
        let note = |file: &str| notes.iter().any(|note| note.contains(file));
        assert!(note("config.toml isn't from config sync"), "{notes:?}");
        assert!(note("mcp-config.json isn't from config sync"), "{notes:?}");
        home.apply();
        assert_eq!(text_of(&codex), toml);
        home.share_servers("");
        home.apply();
        assert_eq!(text_of(&copilot), json);
        assert_eq!(text_of(&codex), toml);
    }

    /// With only Gemini CLI installed.
    fn home() -> Home {
        let home = Home::with(&["gemini"]);
        home.share_servers(ISSUES);
        home
    }

    fn settings(home: &Home) -> PathBuf {
        home.paths.in_home(".gemini/settings.json")
    }

    fn notes(home: &Home) -> Vec<String> {
        let tools = home.plan().tools.into_iter();
        tools.flat_map(|tool| tool.notes).collect()
    }

    #[test]
    fn a_server_goes_next_to_the_users_own_and_comes_out_again() {
        let home = home();
        let mine = "{\r\n\t\"theme\": \"x\",\r\n\t\"mcpServers\": {\r\n\t\t\"mine\": {\"url\": \"u\"}\r\n\t}\r\n}";
        put(&settings(&home), mine);
        assert_eq!(home.changes().remove(0).lines, [added(SHOWN)]);
        assert_eq!(home.apply().written, [settings(&home)]);
        let with = text_of(&settings(&home));
        assert!(with.starts_with(&mine[..mine.len() - 7]), "{with}");
        assert!(with.contains("\r\n\t\t\"issues\": {\r\n\t\t\t\"command\": \"npx\""));
        assert!(home.changes().is_empty());

        // One more, one changed.
        home.share_servers(&format!("{DOCS}{}", ISSUES.replace("-y", "-q")));
        let lines = home.changes().remove(0).lines;
        let docs = r#""docs": {"httpUrl":"https://x.example/mcp"}"#;
        assert_eq!(
            lines,
            [
                added(docs),
                removed(SHOWN),
                added(&SHOWN.replace("-y", "-q"))
            ]
        );
        home.apply();

        // An empty file takes them all out.
        home.share_servers("# nothing\n");
        home.apply();
        assert_eq!(text_of(&settings(&home)), mine);
        assert_eq!(notes(&home), [""; 0]);
    }

    #[test]
    fn without_a_shared_file_the_servers_stay() {
        let home = home();
        home.apply();
        let with = text_of(&settings(&home));
        std::fs::remove_file(home.paths.shared_dir().join("mcp.toml")).unwrap();
        home.share("Be brief.");
        assert_eq!(
            home.apply().written,
            [home.paths.in_home(".gemini/GEMINI.md")]
        );
        assert_eq!(text_of(&settings(&home)), with);
        // Neither do the instructions go when only the servers are there.
        std::fs::remove_file(home.paths.shared_dir().join("instructions.md")).unwrap();
        home.share_servers(ISSUES);
        assert!(home.changes().is_empty());
    }

    #[test]
    fn a_server_of_the_users_with_the_same_name_stays_until_they_take_it_out() {
        let home = home();
        let mine = "{\"mcpServers\": {\"issues\": {\"command\": \"mine-hunter2\"}}}";
        put(&settings(&home), mine);
        assert!(home.changes().is_empty());
        let note = notes(&home).remove(0);
        assert!(note.contains("\"issues\"") && note.contains("isn't from config sync"));
        assert!(
            note.contains("settings.json") && !note.contains("hunter2"),
            "{note}"
        );
        home.apply();
        // Not taken out either.
        home.share_servers("");
        assert!(home.changes().is_empty());
        assert_eq!(text_of(&settings(&home)), mine);

        home.share_servers(ISSUES);
        put(&settings(&home), "{\"mcpServers\": {}}");
        assert_eq!(home.changes().remove(0).lines, [added(SHOWN)]);
    }

    #[test]
    fn a_server_changed_since_it_was_written_stays() {
        let home = home();
        home.apply();
        let ours = text_of(&settings(&home));
        let changed = ours.replace("npx", "bunx");
        put(&settings(&home), &changed);
        home.share_servers(&ISSUES.replace("-y", "-q"));
        assert!(home.changes().is_empty());
        let note = notes(&home).remove(0);
        assert!(note.contains("was changed since"), "{note}");
        home.apply();

        // Put back as it was, it is ours again.
        put(&settings(&home), &ours);
        assert_eq!(home.changes().len(), 1);

        // Changed and no longer shared: it is the user's from now on.
        put(&settings(&home), &changed);
        home.share_servers("");
        assert!(notes(&home)[0].contains("isn't taken out"));
        home.apply();
        assert_eq!(notes(&home), [""; 0]);
        assert_eq!(text_of(&settings(&home)), changed);
    }

    #[test]
    fn one_that_is_the_same_already_stays_the_users() {
        let home = home();
        home.apply();
        let same = text_of(&settings(&home));
        std::fs::remove_file(home.paths.sync_file()).unwrap();
        assert!(home.changes().is_empty());
        let note = notes(&home).remove(0);
        assert!(note.contains("isn't from config sync"), "{note}");
        home.apply();
        home.share_servers("");
        assert!(home.changes().is_empty());
        assert_eq!(text_of(&settings(&home)), same);
    }

    #[test]
    fn settings_with_comments_are_left_alone_and_the_instructions_still_go_on() {
        let home = home();
        home.share("Be brief.");
        let mine = "{\n  // hunter2\n}\n";
        put(&settings(&home), mine);
        let plan = home.plan();
        let left: Vec<_> = plan.tools.iter().flat_map(|tool| &tool.left).collect();
        assert_eq!((left.len(), &left[0].file), (1, &settings(&home)));
        let Why::Untouched(why) = &left[0].why else {
            panic!("{left:?}")
        };
        assert!(
            why.contains("comments") && !why.contains("hunter2"),
            "{why}"
        );
        let written = apply(&home.paths, &plan).written;
        assert_eq!(written, [home.paths.in_home(".gemini/GEMINI.md")]);
        assert_eq!(text_of(&settings(&home)), mine);
    }

    #[test]
    fn each_config_directory_has_servers_of_its_own() {
        let mut home = home();
        home.apply();
        let usual = settings(&home);
        let other = home.paths.home.join("other");
        home.paths.tool_dirs = vec![(ToolId::Gemini, other.clone())];
        assert_eq!(home.apply().written, [other.join("settings.json")]);
        home.share_servers("");
        home.apply();
        // What is known about the first one is still there.
        assert!(text_of(&usual).contains("issues"));
        home.paths.tool_dirs.clear();
        assert_eq!(home.changes().remove(0).lines, [removed(SHOWN)]);
    }

    #[test]
    fn a_server_that_was_written_but_not_remembered_is_still_ours() {
        let home = home();
        home.apply();
        let before = std::fs::read(home.paths.sync_file()).unwrap();
        home.share_servers(&ISSUES.replace("-y", "-q"));
        home.apply();
        // Stopped right after the settings were written.
        std::fs::write(home.paths.sync_file(), before).unwrap();
        assert!(home.changes().is_empty());
        home.apply();
        home.share_servers("");
        assert_eq!(home.changes().len(), 1);
    }

    #[test]
    fn a_run_that_changed_nothing_forgets_nothing() {
        let home = home();
        // This one looked after the other had written the settings, and before
        // it had saved whose they are.
        let other = home.plan();
        let written = apply(&home.paths, &other).written;
        let remembered = std::fs::read(home.paths.sync_file()).unwrap();
        std::fs::remove_file(home.paths.sync_file()).unwrap();
        let late = home.plan();
        std::fs::write(home.paths.sync_file(), &remembered).unwrap();
        apply(&home.paths, &late);
        assert_eq!(written.len(), 1);
        assert_eq!(std::fs::read(home.paths.sync_file()).unwrap(), remembered);
    }

    #[test]
    fn settings_that_need_no_change_are_not_looked_at() {
        let home = home();
        home.share_servers("");
        put(&settings(&home), "{\n  // mine\n}\n");
        let plan = home.plan();
        assert!(plan.tools.iter().all(|tool| tool.left.is_empty()));
    }

    #[test]
    fn what_could_not_be_written_is_not_remembered_as_ours() {
        let home = home();
        put(&settings(&home), "{}");
        let plan = home.plan();
        // Someone else was faster, with the same name.
        let theirs = "{\"mcpServers\": {\"issues\": {\"command\": \"npx\"}}}";
        put(&settings(&home), theirs);
        assert_eq!(
            apply(&home.paths, &plan).written,
            [""; 0].map(PathBuf::from)
        );
        assert!(!home.paths.sync_file().exists());
    }
}
