use std::process::{Command as Process, Stdio};

use anyhow::{Context, Result};
use clap::Parser;

use cli_workspaces::cli::{
    Cli, Command, ConfigCommand, FolderCommand, ProfileCommand, WorkspaceCommand,
};
use cli_workspaces::paths::Paths;
use cli_workspaces::profiles::{self, AddOptions};
use cli_workspaces::workspaces::{self, SetOptions, WorkspaceOptions};
use cli_workspaces::{detect, doctor, folders, history, launcher, logging, sync};

fn main() {
    quiet_on_closed_stdout();
    let code = match real_main() {
        Ok(code) => code,
        Err(err) => {
            eprintln!("cliws: {err:#}");
            1
        }
    };
    std::process::exit(code);
}

/// `println!` panics when the reader of a pipe goes away (`cliws ws list | head`).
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
    tracing::info!(version = cli_workspaces::version::LONG, "cliws started");

    let Some(command) = cli.command else {
        return open_desktop_app(&paths);
    };
    match command {
        Command::Tui => return cli_workspaces::tui::run(&paths),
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
                    env: args
                        .env
                        .iter()
                        .map(|pair| profiles::parse_env_pair(pair))
                        .collect::<Result<_>>()?,
                    args: args.args,
                    force: args.force,
                },
            )?,
            ProfileCommand::Rm { name } => profiles::remove(&paths, &name)?,
        },
        Command::Workspace(args) => match args.command {
            WorkspaceCommand::List { folder } => workspaces::list(&paths, folder.as_deref())?,
            WorkspaceCommand::Show { name } => workspaces::show(&paths, &name)?,
            WorkspaceCommand::Icons => workspaces::icons(),
            WorkspaceCommand::Colors => workspaces::colors(),
            WorkspaceCommand::Layouts => workspaces::layouts(),
            WorkspaceCommand::Add {
                name,
                dir,
                folder,
                icon,
                color,
                layout,
                panes,
            } => workspaces::add(
                &paths,
                &name,
                WorkspaceOptions {
                    dir,
                    folder,
                    icon,
                    color,
                    layout,
                    panes,
                    ..WorkspaceOptions::default()
                },
            )?,
            WorkspaceCommand::Set {
                name,
                dir,
                folder,
                no_folder,
                icon,
                color,
                no_icon,
                no_color,
                layout,
                panes,
                no_layout,
                commands,
                no_commands,
            } => workspaces::set(
                &paths,
                &name,
                SetOptions {
                    dir,
                    folder,
                    clear_folder: no_folder,
                    icon,
                    color,
                    clear_icon: no_icon,
                    clear_color: no_color,
                    layout,
                    panes: (!panes.is_empty()).then_some(panes),
                    clear_layout: no_layout,
                    remove_commands: no_commands,
                    commands: commands
                        .iter()
                        .map(|text| workspaces::split_command(text))
                        .collect::<Result<_>>()?,
                },
            )?,
            WorkspaceCommand::Rename { old, new } => workspaces::rename(&paths, &old, &new)?,
            WorkspaceCommand::Rm { name } => workspaces::remove(&paths, &name)?,
            WorkspaceCommand::Path { name } => workspaces::path(&paths, &name)?,
            WorkspaceCommand::Open { name, here } => {
                return workspaces::open(&paths, &name, here);
            }
        },
        Command::Folder(command) => match command {
            FolderCommand::List => folders::list(&paths)?,
            FolderCommand::Add { path, color } => folders::add(&paths, &path, color)?,
            FolderCommand::Set {
                path,
                color,
                no_color,
            } => folders::set(&paths, &path, color, no_color)?,
            FolderCommand::Rename { old, new } => folders::rename_cmd(&paths, &old, &new)?,
            FolderCommand::Rm { path } => folders::remove_cmd(&paths, &path)?,
            FolderCommand::DefaultColor { color, none } => {
                folders::default_color(&paths, color, none)?;
            }
        },
        Command::History(args) => history::cmd(
            &paths,
            &history::Options {
                query: args.query.join(" "),
                tool: args.tool,
                project: args.project,
                limit: args.limit as usize,
                json: args.json,
            },
        )?,
        Command::Resume(args) => return history::resume_cmd(&paths, &args.id),
        Command::Sync(args) if args.init => sync::init_cmd(&paths)?,
        Command::Sync(args) => {
            let options = sync::Options {
                tool: args.tool,
                profile: args.profile,
                only_new_commands: false,
            };
            return Ok(sync::cmd(&paths, &options, args.apply)?);
        }
        Command::Config(ConfigCommand::Path) => println!("{}", paths.config_file().display()),
    }
    Ok(0)
}

/// Start the desktop app (`cliws-app`) in this folder and return right away.
fn open_desktop_app(paths: &Paths) -> Result<i32> {
    let name = if cfg!(windows) {
        "cliws-app.exe"
    } else {
        "cliws-app"
    };
    let beside_us = std::env::current_exe()
        .ok()
        .map(|exe| exe.with_file_name(name))
        .filter(|path| path.is_file());
    let app = beside_us
        .or_else(|| detect::find_binary("cliws-app", paths))
        .context(
            "the CLI Workspaces window (cliws-app) isn't installed next to cliws; \
             build it with `.\\build.cmd app`, or use `cliws tui` to work inside this terminal",
        )?;
    Process::new(&app)
        .current_dir(&paths.cwd)
        .env("CLIWS_LAUNCH_CWD", &paths.cwd)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .with_context(|| format!("starting {}", app.display()))?;
    println!("Opening the CLI Workspaces window.");
    Ok(0)
}
