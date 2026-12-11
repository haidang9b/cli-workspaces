use anyhow::Result;
use clap::Parser;

use termdock::cli::{Cli, Command, ConfigCommand, ProfileCommand, WorkspaceCommand};
use termdock::paths::Paths;
use termdock::profiles::{self, AddOptions};
use termdock::workspaces::{self, SetOptions, WorkspaceOptions};
use termdock::{doctor, launcher, logging};

fn main() {
    quiet_on_closed_stdout();
    let code = match real_main() {
        Ok(code) => code,
        Err(err) => {
            eprintln!("termdock: {err:#}");
            1
        }
    };
    std::process::exit(code);
}

/// `println!` panics when the reader of a pipe goes away (`termdock ws list | head`).
/// That isn't an error for a command-line tool: exit quietly instead.
fn quiet_on_closed_stdout() {
    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let message = info
            .payload()
            .downcast_ref::<String>()
            .map(String::as_str)
            .or_else(|| info.payload().downcast_ref::<&str>().copied())
            .unwrap_or("");
        if message.starts_with("failed printing to stdout") {
            std::process::exit(0);
        }
        default_hook(info);
    }));
}

/// Returns the process exit code. Kept apart from `main` so the log guard is
/// dropped (and logs flushed) before the process exits.
fn real_main() -> Result<i32> {
    let cli = Cli::parse();
    let paths = Paths::from_env()?;
    let _log_guard = logging::init(&paths.logs_dir());
    tracing::info!(version = env!("CARGO_PKG_VERSION"), "termdock started");

    let Some(command) = cli.command else {
        return termdock::tui::run(&paths);
    };
    match command {
        Command::Doctor(args) => doctor::cmd(&paths, args.json)?,
        Command::Run(args) => {
            return launcher::cmd(
                &paths,
                args.tool,
                args.profile.as_deref(),
                args.workspace.as_deref(),
                &args.args,
            );
        }
        Command::Profile(command) => match command {
            ProfileCommand::List => profiles::list(&paths)?,
            ProfileCommand::Show { name } => profiles::show(&paths, &name)?,
            ProfileCommand::Add(args) => profiles::add(
                &paths,
                &args.name,
                AddOptions {
                    tool: args.tool,
                    cwd: args.cwd,
                    config_dir: args.config_dir,
                    env: args.env,
                    args: args.args,
                    force: args.force,
                },
            )?,
            ProfileCommand::Rm { name } => profiles::remove(&paths, &name)?,
        },
        Command::Workspace(args) => match args.command {
            WorkspaceCommand::List => workspaces::list(&paths)?,
            WorkspaceCommand::Show { name } => workspaces::show(&paths, &name)?,
            WorkspaceCommand::Icons => workspaces::icons(),
            WorkspaceCommand::Colors => workspaces::colors(),
            WorkspaceCommand::Add {
                name,
                dir,
                icon,
                color,
            } => workspaces::add(&paths, &name, WorkspaceOptions { dir, icon, color })?,
            WorkspaceCommand::Set {
                name,
                dir,
                icon,
                color,
                no_icon,
                no_color,
            } => workspaces::set(
                &paths,
                &name,
                SetOptions {
                    dir,
                    icon,
                    color,
                    clear_icon: no_icon,
                    clear_color: no_color,
                },
            )?,
            WorkspaceCommand::Rename { old, new } => workspaces::rename(&paths, &old, &new)?,
            WorkspaceCommand::Rm { name } => workspaces::remove(&paths, &name)?,
            WorkspaceCommand::Path { name } => workspaces::path(&paths, &name)?,
            WorkspaceCommand::Open { name, here } => {
                return workspaces::open(&paths, &name, here);
            }
        },
        Command::Config(ConfigCommand::Path) => println!("{}", paths.config_file().display()),
    }
    Ok(0)
}
