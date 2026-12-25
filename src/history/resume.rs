//! `cliws resume`: go on with a saved session, in the program it belongs to.
//!
//! What would be started is [`launcher::resume_plan`]'s business, for every
//! surface. Here is which one is meant, and the command.

use std::io::{self, IsTerminal, Write};

use anyhow::{Result, bail, ensure};

use super::{SavedSession, list_with, table};
use crate::config::Config;
use crate::paths::Paths;
use crate::state::now;
use crate::{detect, launcher};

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
    write!(
        output,
        "\"{title}\" changed less than a minute ago, so it may still be running somewhere.\n\
         Two at once would write to the same file. Resume it anyway? [y/N] "
    )?;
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
    use crate::adapters::ToolId;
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
    fn only_a_clear_yes_is_a_yes() {
        for yes in ["y\n", "Y\r\n", " yes \n", "YES"] {
            assert!(is_yes(yes), "{yes:?}");
        }
        for no in ["", "\n", "n\n", "no\n", "yy\n", "yesterday\n", "\u{4}"] {
            assert!(!is_yes(no), "{no:?}");
        }
    }
}
