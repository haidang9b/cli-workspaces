//! `cliws resume`: go on with a saved session, in the program it belongs to.
//!
//! What would be started is [`launcher::resume_plan`]'s business, for every
//! surface. Here is which one is meant, and the command.

use std::io::{self, IsTerminal, Write};
use std::path::PathBuf;

use anyhow::{Context, Result, bail, ensure};

use super::{SavedSession, list_with, table};
use crate::adapters::ToolId;
use crate::config::Config;
use crate::detect;
use crate::launcher::{self, Launch};
use crate::paths::Paths;
use crate::state::now;

/// The saved sessions whose id is `id` or, without one, starts with it. Two
/// can have the same id: a tool may keep a copy in another directory.
pub fn matching<'a>(all: &'a [SavedSession], id: &str) -> Vec<&'a SavedSession> {
    if id.is_empty() {
        return Vec::new();
    }
    let exact: Vec<&SavedSession> = all.iter().filter(|session| session.id == id).collect();
    if !exact.is_empty() {
        return exact;
    }
    all.iter()
        .filter(|session| session.id.starts_with(id))
        .collect()
}

/// The saved session of `tool` with exactly this id, as its file is now: when
/// one is picked from a list, something may have written to it since. `label`
/// is what it was marked with ([`SavedSession::label`]), or one of the ways to
/// start the tool in it: a copy of it can be in another profile's config dir.
pub fn find(paths: &Paths, tool: ToolId, label: &str, id: &str) -> Result<SavedSession> {
    // Without the config, one that several profiles share would look like the
    // tool's own.
    let config = Config::load(&paths.config_file())?;
    let mut found = list_with(paths, &config, Some(tool));
    found.retain(|session| {
        let mut starts = session.starts.iter();
        session.id == id
            && (session.label() == label || starts.any(|start| start.label(tool) == label))
    });
    match found.len() {
        0 | 1 => found
            .pop()
            .context("this saved session isn't there anymore"),
        count => bail!(
            "{count} saved sessions have this id. Resume the one you mean with its own CLI, in \
             its folder on disk"
        ),
    }
}

/// A saved session that can be resumed, as things were when it was looked at.
#[derive(Debug, Clone)]
pub struct Resumable {
    pub session: SavedSession,
    /// What goes on with it: its tool, with the profile it belongs to.
    pub launch: Launch,
    /// Where it goes on.
    pub dir: PathBuf,
    /// Something wrote to it just now: ask before two programs do.
    pub may_be_running: bool,
}

/// Whether the one that was picked from a list ([`find`]) can be resumed, as
/// things are now. The error says what is missing. Starts nothing.
pub fn check(paths: &Paths, tool: ToolId, label: &str, id: &str) -> Result<Resumable> {
    let session = find(paths, tool, label, id)?;
    // Refuses when several profiles share it, so there is one at most.
    let spec = launcher::resume_session_spec(paths, None, &session)?;
    let profile = session.profiles().next().map(str::to_owned);
    Ok(Resumable {
        launch: Launch::Tool { tool, profile },
        dir: spec.cwd,
        may_be_running: session.may_be_running(now()),
        session,
    })
}

/// `cliws resume <id>`
pub fn cmd(paths: &Paths, id: &str) -> Result<i32> {
    let config = Config::load(&paths.config_file())?;
    let all = list_with(paths, &config, None);
    let found = matching(&all, id);
    let session = match found[..] {
        [] => {
            bail!("no saved session has an id that starts with {id:?}; `cliws history` shows them")
        }
        [session] => session,
        [..] => bail!("{}", which_one(&found, id, now())),
    };
    let spec = launcher::resume_plan(session, |adapter| {
        detect::find_binary(adapter.binary_name(), paths)
    })?;
    if session.may_be_running(now()) && !ask(&session.title())? {
        bail!("nothing was started");
    }
    launcher::run(&spec)
}

/// What to ask before resuming the one called `title`, when it may still be running.
pub fn may_be_running_question(title: &str) -> String {
    format!(
        "\"{title}\" changed less than a minute ago, so it may still be running somewhere.\n\
         Two at once would write to the same file. Resume it anyway?"
    )
}

/// Ask whether to resume the one called `title` although it may still be
/// running. Only a person can say yes, so without a terminal it's an error.
fn ask(title: &str) -> Result<bool> {
    let (input, mut output) = (io::stdin(), io::stderr());
    ensure!(
        input.is_terminal() && output.is_terminal(),
        "this saved session changed less than a minute ago, so it may still be running \
         somewhere, and there is no terminal here to ask you in; close it there and try again \
         in a minute"
    );
    write!(output, "{} [y/N] ", may_be_running_question(title))?;
    output.flush()?;
    let mut answer = String::new();
    input.read_line(&mut answer)?;
    Ok(is_yes(&answer))
}

fn is_yes(answer: &str) -> bool {
    let answer = answer.trim();
    answer.eq_ignore_ascii_case("y") || answer.eq_ignore_ascii_case("yes")
}

/// What to say when `id` fits several: which ones, with their whole ids.
fn which_one(found: &[&SavedSession], id: &str, now: u64) -> String {
    let count = found.len();
    let copies = found.windows(2).all(|two| two[0].id == two[1].id);
    let why = if let (Some(first), true) = (found.first(), copies) {
        let of_a_profile = found
            .iter()
            .any(|session| session.profiles().next().is_some());
        let with_it = if of_a_profile {
            " (`cliws run -p <profile>` starts it with the profile shown)"
        } else {
            ""
        };
        format!(
            "{count} saved sessions have the id {:?}. Resume the one you mean with its own \
             CLI, in its folder on disk{with_it}:",
            first.id
        )
    } else {
        format!("{count} saved sessions have an id that starts with {id:?}. Type more of it:")
    };
    let rows = table(found.iter().copied(), usize::MAX, now);
    format!("{why}\n\n{}", rows.trim_end())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Profile;
    use crate::history::Start;

    fn session(id: &str) -> SavedSession {
        SavedSession {
            tool: ToolId::Claude,
            id: id.to_owned(),
            name: None,
            prompt: Some("hi".to_owned()),
            dir: None,
            used: 0,
            changed: 0,
            starts: Vec::new(),
        }
    }

    #[test]
    fn the_start_of_an_id_is_enough_and_a_whole_one_is_exact() {
        let all = ["3f2a-1111", "3f2b-2222", "7d1f", "7d1f-3333"].map(session);
        let found = |id: &str| -> Vec<String> {
            let found = matching(&all, id);
            found
                .into_iter()
                .map(|session| session.id.clone())
                .collect()
        };
        assert_eq!(found("3f2a"), ["3f2a-1111"]);
        assert_eq!(found("3f2"), ["3f2a-1111", "3f2b-2222"]);
        assert_eq!(found("7d1f"), ["7d1f"]);
        assert_eq!(found("7d1f-"), ["7d1f-3333"]);
        for none in ["f2a", "3f2a-1111-", "--resume", ""] {
            assert!(found(none).is_empty(), "{none:?}");
        }
        let copies = ["5e", "5e"].map(session);
        assert_eq!(matching(&copies, "5e").len(), 2);
    }

    #[test]
    fn copies_with_the_same_id_are_not_asked_for_more_of_it() {
        let copies = ["5e", "5e"].map(session);
        let copies: Vec<_> = copies.iter().collect();
        let text = which_one(&copies, "5e", 0);
        assert!(
            text.contains("2 saved sessions have the id \"5e\""),
            "{text}"
        );
        assert!(!text.contains("more of it"), "{text}");
    }

    #[test]
    fn copies_in_the_config_dirs_of_profiles_are_told_apart_by_profile() {
        // As after copying ~/.claude to start a profile with it.
        let copy = |profile: Option<&str>| SavedSession {
            starts: vec![Start {
                profile: profile.map(|name| (name.to_owned(), Profile::new(ToolId::Claude))),
                config_dir: None,
            }],
            ..session("5e1f")
        };
        let copies = [copy(None), copy(Some("work"))];
        let copies: Vec<_> = copies.iter().collect();
        for typed in ["5e", "5e1f"] {
            let text = which_one(&copies, typed, 0);
            assert!(text.contains("have the id \"5e1f\""), "{text}");
            assert!(text.contains("cliws run -p <profile>"), "{text}");
            assert!(text.contains("\nclaude       5e1f"), "{text}");
            assert!(text.contains("\nclaude:work  5e1f"), "{text}");
        }
    }

    #[test]
    fn a_picked_one_is_the_one_of_the_profile_it_was_listed_with() {
        let tmp = tempfile::tempdir().unwrap();
        let paths = Paths::under(tmp.path());
        let work = tmp.path().join("claude-work");
        // As after copying ~/.claude to start a profile with it.
        for config_dir in [&paths.in_home(".claude"), &work] {
            let dir = config_dir.join("projects/-code-api");
            std::fs::create_dir_all(&dir).unwrap();
            let line = r#"{"type":"user","message":{"content":"hi"},"cwd":"/code/api"}"#;
            std::fs::write(dir.join("5e1f.jsonl"), line).unwrap();
        }
        let profiles = |names: &[&str]| {
            let mut text = String::new();
            for name in names {
                text += &format!(
                    "[profiles.{name}]\ntool = \"claude\"\nconfig_dir = '{}'\n",
                    work.display()
                );
            }
            std::fs::create_dir_all(paths.config_file().parent().unwrap()).unwrap();
            std::fs::write(paths.config_file(), text).unwrap();
        };
        let find = |label: &str| find(&paths, ToolId::Claude, label, "5e1f");

        profiles(&["work"]);
        for label in ["claude", "claude:work"] {
            assert_eq!(find(label).unwrap().label(), label);
        }
        let err = find("claude:side").unwrap_err().to_string();
        assert!(err.contains("isn't there anymore"), "{err}");

        // Another profile shares it now: found with both, so that resuming doesn't choose.
        profiles(&["home", "work"]);
        for label in ["claude:work", "claude:home, claude:work"] {
            assert_eq!(find(label).unwrap().starts.len(), 2, "{label}");
        }

        // Without the profiles it could look like nobody else's.
        std::fs::write(paths.config_file(), "[profiles.work\n").unwrap();
        assert!(find("claude").is_err());
    }

    #[test]
    fn a_picked_one_is_found_anew_by_its_whole_id_and_tool() {
        let tmp = tempfile::tempdir().unwrap();
        let paths = Paths::under(tmp.path());
        let save = |project: &str, id: &str| {
            let dir = paths.in_home(".claude/projects").join(project);
            std::fs::create_dir_all(&dir).unwrap();
            let line = r#"{"type":"user","message":{"content":"hi"},"cwd":"/code/api"}"#;
            std::fs::write(dir.join(format!("{id}.jsonl")), line).unwrap();
        };
        save("-code-api", "3f2a-1111");
        save("-code-api", "3f2a-1111-2");
        let found = find(&paths, ToolId::Claude, "claude", "3f2a-1111").unwrap();
        assert_eq!(found.id, "3f2a-1111");
        assert!(found.may_be_running(now()), "as its file is now");

        // The start of an id is for people. One that is gone is never another one.
        for (tool, id) in [
            (ToolId::Claude, "3f2a"),
            (ToolId::Claude, ""),
            (ToolId::Gemini, "3f2a-1111"),
        ] {
            let err = find(&paths, tool, tool.as_str(), id)
                .unwrap_err()
                .to_string();
            assert!(err.contains("isn't there anymore"), "{id:?}: {err}");
        }

        save("-code-web", "3f2a-1111");
        let err = find(&paths, ToolId::Claude, "claude", "3f2a-1111").unwrap_err();
        let err = err.to_string();
        assert!(err.contains("2 saved sessions have this id"), "{err}");
        assert!(!err.contains('\n'), "one line, for the status bar: {err}");
    }

    #[test]
    fn checking_a_picked_one_says_what_goes_on_with_it_or_what_is_missing() {
        let tmp = tempfile::tempdir().unwrap();
        let paths = Paths::under(tmp.path());
        let work = tmp.path().join("claude-work");
        let dir = tmp.path().join("shop");
        let save = |id: &str, cwd: &std::path::Path| {
            let project = work.join("projects/-shop");
            std::fs::create_dir_all(&project).unwrap();
            let line = serde_json::json!({
                "type": "user", "message": { "content": "hi" }, "cwd": cwd,
                "timestamp": "2026-03-01T10:00:00Z",
            });
            let file = project.join(format!("{id}.jsonl"));
            std::fs::write(&file, line.to_string()).unwrap();
            file
        };
        let profile = |name: &str| {
            let text = format!(
                "[profiles.{name}]\ntool = \"claude\"\nconfig_dir = '{}'\n",
                work.display()
            );
            let mut all = std::fs::read_to_string(paths.config_file()).unwrap_or_default();
            all += &text;
            std::fs::create_dir_all(&paths.config_dir).unwrap();
            std::fs::write(paths.config_file(), all).unwrap();
        };
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::create_dir_all(tmp.path().join("bin")).unwrap();
        let file = save("5e1f", &dir);
        save("90ne", &tmp.path().join("gone"));
        profile("work");
        let check = |id: &str| check(&paths, ToolId::Claude, "claude:work", id);

        let err = check("5e1f").unwrap_err().to_string();
        assert!(err.contains("claude isn't installed"), "{err}");
        let stub = tmp.path().join("bin").join(if cfg!(windows) {
            "claude.cmd"
        } else {
            "claude"
        });
        std::fs::write(&stub, "").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&stub, std::fs::Permissions::from_mode(0o755)).unwrap();
        }

        let found = check("5e1f").unwrap();
        assert_eq!(found.launch, "claude:work".parse().unwrap());
        assert_eq!(found.dir, dir);
        assert_eq!(found.session.id, "5e1f");
        assert!(found.may_be_running, "it was written just now");
        let hour_ago = std::time::SystemTime::now() - std::time::Duration::from_secs(3_600);
        let file = std::fs::File::options().write(true).open(file).unwrap();
        file.set_modified(hour_ago).unwrap();
        assert!(!check("5e1f").unwrap().may_be_running);

        let err = check("90ne").unwrap_err().to_string();
        assert!(err.contains("isn't there anymore"), "{err}");

        // Two accounts could be behind it now: neither is chosen.
        profile("home");
        let err = check("5e1f").unwrap_err().to_string();
        assert!(err.contains("-p home -- --resume 5e1f"), "{err}");
        assert!(err.contains("-p work -- --resume 5e1f"), "{err}");
    }

    #[test]
    fn only_a_clear_yes_is_a_yes() {
        for yes in ["y\n", "Y\r\n", " yes \n", "YES"] {
            assert!(is_yes(yes), "{yes:?}");
        }
        for no in ["", "\n", "n\n", "no\n", "yy\n", "yesterday\n", "\u{4}"] {
            assert!(!is_yes(no), "{no:?}");
        }
    }
}
