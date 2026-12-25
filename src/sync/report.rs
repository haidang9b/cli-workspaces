//! `cliws sync`: what it prints.

use super::{Applied, Left, Options, Plan, Result, Shell, ToolPlan, Why, apply, init, plan};
use crate::adapters;
use crate::color::Rgb;
use crate::paths::Paths;
use crate::term;

/// `cliws sync --init`
pub fn init_cmd(paths: &Paths) -> Result<()> {
    for (file, new) in init(paths)? {
        let file = file.display();
        if new {
            println!("Made {file}");
        } else {
            println!("Already there: {file}");
        }
    }
    println!(
        "Write in instructions.md what your CLIs should know in every project, and in mcp.toml \
         which MCP servers they should have. Then run `cliws sync`."
    );
    Ok(())
}

/// `cliws sync`, and with `write` `cliws sync --apply`. Returns the exit code:
/// 1 when a file had to be left as it is.
pub fn cmd(paths: &Paths, options: &Options, write: bool) -> Result<i32> {
    let Some(plan) = plan(paths, options)? else {
        println!("There are no shared files yet. `cliws sync --init` makes them.");
        return Ok(0);
    };
    // Before any output: that ends the program when nobody reads it anymore.
    let applied = write.then(|| apply(paths, &plan));
    print!("{}", render(&plan, applied.as_ref(), term::color_enabled()));
    let mut left = plan.tools.iter().flat_map(|tool| &tool.left);
    let failed = left.next().is_some() || applied.is_some_and(|applied| !applied.left.is_empty());
    Ok(i32::from(failed))
}

/// The whole output. `applied`: what came of the plan, if it was written.
fn render(plan: &Plan, applied: Option<&Applied>, color: bool) -> String {
    const GREEN: Rgb = Rgb(0x22, 0xc5, 0x5e);
    const RED: Rgb = Rgb(0xef, 0x44, 0x44);
    let mut out = String::new();
    let command = plan.options.command();
    let left_alone = |left: &Left| match left.why {
        Why::Changed => format!("{}. Run `{command}` again\n", left.message()),
        _ => format!("{}\n", left.message()),
    };
    for tool in &plan.tools {
        let name = adapters::get(tool.tool).display_name();
        for change in &tool.changes {
            let new = if change.is_new() { " (new)" } else { "" };
            out += &format!("{name}: {}{new}\n", change.file.display());
            for line in &change.lines {
                let (sign, text) = line.shown();
                let rgb = if sign == '+' { GREEN } else { RED };
                out += &term::paint(&format!("  {sign} {text}"), Some(rgb), color);
                out.push('\n');
            }
            out.push('\n');
        }
    }
    for tool in plan
        .tools
        .iter()
        .filter(|tool| !tool.commands.lines.is_empty())
    {
        out += &format!(
            "{}: its MCP servers are in a file that config sync never opens. Run this yourself \
             in {}:\n",
            adapters::get(tool.tool).display_name(),
            Shell::here().name()
        );
        for line in &tool.commands.lines {
            out += &format!("  {line}\n");
        }
        out.push('\n');
    }
    for tool in &plan.tools {
        let name = adapters::get(tool.tool).display_name();
        if tool.skipped {
            out += &format!("{name}: skipped, it isn't installed\n");
        }
        for note in tool.commands.notes.iter().chain(&tool.notes) {
            out += &format!("{name}: {note}\n");
        }
    }
    if !plan.other_profiles.is_empty() {
        out += &format!(
            "Profiles with a config folder of their own aren't included: {}. `cliws sync --profile \
             <name>` does only that one.\n",
            plan.other_profiles.join(", ")
        );
    }
    let left: String = plan
        .tools
        .iter()
        .flat_map(|tool| &tool.left)
        .chain(applied.iter().flat_map(|applied| &applied.left))
        .map(left_alone)
        .collect();
    out += &left;
    if !out.is_empty() && !out.ends_with("\n\n") {
        out.push('\n');
    }

    let any = |has: fn(&ToolPlan) -> bool| plan.tools.iter().any(has);
    let changes = plan.has_changes();
    let new_commands = plan.new_commands();
    match applied {
        Some(applied) => {
            if !applied.written.is_empty() {
                out += "Written.\n";
            }
            if let Some(backup) = &applied.backup {
                out += &format!("Backup: {}\n", backup.display());
            }
            if let Some(tool) = new_commands {
                let again = match plan.options.profile {
                    Some(_) => command,
                    None => format!("cliws sync --tool {}", tool.tool),
                };
                out += &format!("The commands are for you to run. `{again}` shows them again.\n");
            }
        }
        None => {
            if changes {
                out += &format!(
                    "Nothing is written yet. `{command} --apply` writes it, after a backup.\n"
                );
            }
            if new_commands.is_some() {
                let why = match plan.options.profile {
                    Some(_) => ", so that it can say later what to change",
                    None => ". After that `cliws sync` shows only new ones",
                };
                out += &format!("`{command} --apply` remembers that you saw the commands{why}.\n");
            }
        }
    }
    if changes || new_commands.is_some() || !left.is_empty() {
    } else if plan.tools.iter().all(|tool| tool.skipped) {
        out += "None of the CLIs is installed. `cliws sync --tool <cli>` does one anyway.\n";
    } else if any(|tool| !tool.notes.is_empty() || !tool.commands.lines.is_empty()) {
        out += "Everything else is up to date.\n";
    } else {
        out += "Everything is up to date.\n";
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::adapters::ToolId;
    use crate::sync::memory::Servers;
    use crate::sync::{Change, Line};

    fn change(file: &str, before: Option<&str>, lines: &[Line]) -> Change {
        Change {
            file: file.into(),
            lines: lines.to_vec(),
            before: before.map(str::to_owned),
            after: "not shown".to_owned(),
        }
    }

    fn added(text: &str) -> Line {
        Line::Added(text.to_owned())
    }

    fn removed(text: &str) -> Line {
        Line::Removed(text.to_owned())
    }

    fn tool(tool: ToolId, changes: Vec<Change>) -> ToolPlan {
        ToolPlan {
            changes,
            ..ToolPlan::new(tool, false)
        }
    }

    #[test]
    fn the_output_names_the_cli_and_the_file_and_shows_the_lines() {
        let plan = Plan {
            tools: vec![tool(
                ToolId::Claude,
                vec![
                    change("home/.claude/CLAUDE.md", None, &[added("Be brief.")]),
                    change(
                        "work/CLAUDE.md",
                        Some("not shown"),
                        &[removed("Use\ttabs."), added("\x1b[2JUse spaces.")],
                    ),
                ],
            )],
            ..Plan::default()
        };
        insta::assert_snapshot!(render(&plan, None, false), @r"
        Claude Code: home/.claude/CLAUDE.md (new)
          + Be brief.

        Claude Code: work/CLAUDE.md
          - Use	tabs.
          + �[2JUse spaces.

        Nothing is written yet. `cliws sync --apply` writes it, after a backup.
        ");
        let colored = render(&plan, None, true);
        assert!(colored.contains("\x1b[38;2;34;197;94m  + Be brief.\x1b[0m"));
    }

    #[test]
    fn what_was_skipped_or_left_alone_is_said_in_a_line_each() {
        let left = |file: &str, reason: &str| Left {
            file: file.into(),
            why: Why::Untouched(reason.to_owned()),
        };
        let mut gemini = tool(ToolId::Gemini, Vec::new());
        gemini.left = vec![left("home/.gemini/GEMINI.md", "it isn't written in UTF-8")];
        let mut codex = tool(
            ToolId::Codex,
            vec![change("home/.codex/AGENTS.md", None, &[added("Be brief.")])],
        );
        codex.notes = vec!["Something to know.".to_owned()];
        let mut copilot = tool(ToolId::Copilot, Vec::new());
        copilot.skipped = true;
        let plan = Plan {
            tools: vec![copilot, gemini, codex],
            ..Plan::default()
        };
        insta::assert_snapshot!(render(&plan, None, false), @r"
        Codex CLI: home/.codex/AGENTS.md (new)
          + Be brief.

        GitHub Copilot CLI: skipped, it isn't installed
        Codex CLI: Something to know.
        Left as it is: home/.gemini/GEMINI.md: it isn't written in UTF-8

        Nothing is written yet. `cliws sync --apply` writes it, after a backup.
        ");
        let applied = Applied {
            written: vec!["home/.codex/AGENTS.md".into()],
            left: vec![
                Left {
                    file: "home/.claude/CLAUDE.md".into(),
                    why: Why::Changed,
                },
                Left {
                    file: "home/.codex/config.toml".into(),
                    why: Why::Incomplete {
                        error: "the disk is full".to_owned(),
                        backup: Some("backups/now".into()),
                    },
                },
            ],
            backup: Some("backups/now".into()),
        };
        insta::assert_snapshot!(render(&plan, Some(&applied), false), @r"
        Codex CLI: home/.codex/AGENTS.md (new)
          + Be brief.

        GitHub Copilot CLI: skipped, it isn't installed
        Codex CLI: Something to know.
        Left as it is: home/.gemini/GEMINI.md: it isn't written in UTF-8
        Left as it is: home/.claude/CLAUDE.md: it changed since it was compared. Run `cliws sync` again
        May be incomplete now: home/.codex/config.toml: the disk is full. As it was before, it is in backups/now

        Written.
        Backup: backups/now
        ");
    }

    #[test]
    fn commands_are_for_the_user_to_run() {
        let mut claude = tool(ToolId::Claude, Vec::new());
        claude.commands.lines = vec!["claude mcp add x".to_owned()];
        claude.ours = Some(("home/.claude".into(), Servers::new()));
        let mut plan = Plan {
            tools: vec![claude],
            ..Plan::default()
        };
        let shell = Shell::here().name();
        let heading = format!(
            "Claude Code: its MCP servers are in a file that config sync never opens. Run this \
             yourself in {shell}:\n  claude mcp add x\n\n"
        );
        assert_eq!(
            render(&plan, None, false),
            format!(
                "{heading}`cliws sync --apply` remembers that you saw the commands. After that \
                 `cliws sync` shows only new ones.\n"
            )
        );
        assert_eq!(
            render(&plan, Some(&Applied::default()), false),
            format!(
                "{heading}The commands are for you to run. `cliws sync --tool claude` shows them \
                 again.\n"
            )
        );
        // Shown before, and again because the CLI was named.
        plan.tools[0].ours = None;
        assert_eq!(
            render(&plan, None, false),
            format!("{heading}Everything else is up to date.\n")
        );
    }

    #[test]
    fn what_to_run_next_has_the_same_options() {
        let mut plan = Plan {
            options: Options {
                profile: Some("work".to_owned()),
                ..Options::default()
            },
            tools: vec![tool(ToolId::Claude, vec![change("a", None, &[added("b")])])],
            ..Plan::default()
        };
        assert!(render(&plan, None, false).contains("`cliws sync --profile work --apply`"));
        // A plain `cliws sync` never shows a profile's.
        let mut commands = tool(ToolId::Claude, Vec::new());
        commands.commands.lines = vec!["cliws run claude".to_owned()];
        commands.ours = Some(("claude-work".into(), Servers::new()));
        let changes = std::mem::replace(&mut plan.tools, vec![commands]);
        let text = render(&plan, None, false);
        let remembers = "\n`cliws sync --profile work --apply` remembers that you saw the commands, \
                         so that it can say later what to change.\n";
        assert!(text.ends_with(remembers), "{text}");
        plan.tools = changes;
        plan.options = Options {
            tool: Some(ToolId::Claude),
            ..Options::default()
        };
        assert!(render(&plan, None, false).contains("`cliws sync --tool claude --apply`"));
        plan.other_profiles = vec!["work".to_owned(), "home".to_owned()];
        assert!(render(&plan, None, false).contains(
            "\nProfiles with a config folder of their own aren't included: work, home. `cliws sync \
             --profile <name>` does only that one.\n"
        ));
    }

    #[test]
    fn with_nothing_to_do_it_says_so() {
        let mut plan = Plan {
            tools: vec![
                tool(ToolId::Claude, Vec::new()),
                tool(ToolId::Codex, Vec::new()),
            ],
            ..Plan::default()
        };
        assert_eq!(render(&plan, None, false), "Everything is up to date.\n");
        plan.tools[0].notes = vec!["A server of yours stays.".to_owned()];
        let output = "Claude Code: A server of yours stays.\n\nEverything else is up to date.\n";
        assert_eq!(render(&plan, None, false), output);
        plan.tools[0].notes.clear();
        plan.tools.iter_mut().for_each(|tool| tool.skipped = true);
        let nothing = render(&plan, None, false);
        assert!(
            !nothing.contains("up to date") && nothing.contains("--tool"),
            "{nothing}"
        );
    }
}
