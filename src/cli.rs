//! Command-line interface. Only commands that actually work are listed here.

use std::ffi::OsString;
use std::path::PathBuf;

use clap::{Args, Parser, Subcommand};

use crate::adapters::ToolId;
use crate::launcher::Launch;
use crate::layout::Layout;

#[derive(Debug, Parser)]
#[command(
    name = "cliws",
    version = crate::version::LONG,
    about = "Manage the terminals you run AI coding CLIs in",
    long_about = "CLI Workspaces launches and organizes the real AI coding CLIs \
                  (Claude Code, Copilot CLI, Gemini CLI, Codex CLI). \
                  It never replaces them, never calls a model API, and never \
                  touches their login credentials.\n\n\
                  Run `cliws` with no command to open the CLI Workspaces window: \
                  your workspaces on the left, sessions as tabs, git status in the corner. \
                  `cliws tui` opens the same thing inside this terminal."
)]
pub struct Cli {
    /// Leave out to open the desktop window.
    #[command(subcommand)]
    pub command: Option<Command>,
}

#[derive(Debug, Subcommand)]
pub enum Command {
    /// Open the terminal manager inside this terminal (workspaces, tabs, git status)
    Tui,
    /// Show which AI CLIs are installed, their versions, and where they keep config and sessions
    Doctor(DoctorArgs),
    /// Start a CLI in this terminal, optionally with a profile
    Run(RunArgs),
    /// Manage launch profiles (tool, start folder, config folder, args, env)
    #[command(subcommand)]
    Profile(ProfileCommand),
    /// Saved folders you work in, each with a name, icon and color
    #[command(visible_alias = "ws")]
    Workspace(WorkspaceArgs),
    /// Folders that group your workspaces, such as work/ and learning/ (nested ok)
    #[command(subcommand)]
    Folder(FolderCommand),
    /// List the conversations your CLIs saved, the most recently used first
    /// (Claude Code's, Gemini CLI's and GitHub Copilot CLI's for now)
    History(HistoryArgs),
    /// Go on with a saved session: its own CLI resumes it, in the folder on disk it belongs to
    /// and with its profile (not GitHub Copilot CLI's yet)
    Resume(ResumeArgs),
    /// Config sync: write your instructions and MCP servers once, for every project and CLI.
    /// Shows what would change in the CLIs' own files, and writes only with --apply
    Sync(SyncArgs),
    /// Your CLI Workspaces config file
    #[command(subcommand)]
    Config(ConfigCommand),
}

#[derive(Debug, Args)]
pub struct HistoryArgs {
    /// Only those with all these words in their title, first prompt or folder on disk
    pub query: Vec<String>,
    /// Only this CLI's
    #[arg(long, value_enum)]
    pub tool: Option<ToolId>,
    /// Only those of this folder on disk, or of one inside it
    #[arg(long, value_name = "DIR")]
    pub project: Option<PathBuf>,
    /// How many to show at most
    #[arg(short = 'n', long, value_name = "N", default_value_t = 20,
          value_parser = clap::value_parser!(u32).range(1..))]
    pub limit: u32,
    /// Print them as JSON
    #[arg(long)]
    pub json: bool,
}

#[derive(Debug, Args)]
pub struct ResumeArgs {
    /// Its id, or the start of it, as `cliws history` shows it
    pub id: String,
}

#[derive(Debug, Args)]
pub struct SyncArgs {
    /// Make the shared files you write in, those that aren't there yet
    #[arg(long, conflicts_with = "apply")]
    pub init: bool,
    /// Only this CLI, also when it isn't installed
    #[arg(long, value_enum, conflicts_with = "init")]
    pub tool: Option<ToolId>,
    /// Only this profile's CLI, in the config folder that the profile gives it
    #[arg(short, long, conflicts_with_all = ["init", "tool"])]
    pub profile: Option<String>,
    /// Write the changes, after a backup of each file
    #[arg(long)]
    pub apply: bool,
}

#[derive(Debug, Args)]
pub struct DoctorArgs {
    /// Print the report as JSON
    #[arg(long)]
    pub json: bool,
}

#[derive(Debug, Args)]
pub struct RunArgs {
    /// Which CLI to start; optional when --profile is given
    #[arg(value_enum)]
    pub tool: Option<ToolId>,
    /// Profile to apply
    #[arg(short, long)]
    pub profile: Option<String>,
    /// Start in this workspace's folder (wins over the profile's cwd)
    #[arg(short, long)]
    pub workspace: Option<String>,
    /// Arguments passed straight to the CLI, after `--`
    #[arg(last = true)]
    pub args: Vec<OsString>,
}

#[derive(Debug, Subcommand)]
pub enum ProfileCommand {
    /// List profiles
    List,
    /// Show one profile
    Show { name: String },
    /// Add a profile, or replace one with --force
    Add(ProfileAddArgs),
    /// Remove a profile
    Rm { name: String },
}

#[derive(Debug, Args)]
pub struct ProfileAddArgs {
    /// Profile name: letters, digits, '-' and '_'
    pub name: String,
    /// Which CLI this profile starts
    #[arg(long, value_enum)]
    pub tool: ToolId,
    /// Directory to start the CLI in
    #[arg(long)]
    pub cwd: Option<PathBuf>,
    /// Separate config dir for the CLI (Claude Code and Codex only), so this
    /// profile has its own login
    #[arg(long)]
    pub config_dir: Option<PathBuf>,
    /// Plain env var, KEY=VALUE (repeatable). Keys, tokens and passwords are refused
    // Taken apart by `profiles::parse_env_pair`, not here: clap's own message
    // would repeat a value it can't parse, and that may be a token.
    #[arg(long = "env", value_name = "KEY=VALUE")]
    pub env: Vec<String>,
    /// Extra argument for the CLI (repeatable)
    #[arg(long = "arg", allow_hyphen_values = true)]
    pub args: Vec<String>,
    /// Replace the profile if it already exists
    #[arg(long)]
    pub force: bool,
}

#[derive(Debug, Args)]
pub struct WorkspaceArgs {
    #[command(subcommand)]
    pub command: WorkspaceCommand,
}

#[derive(Debug, Subcommand)]
pub enum WorkspaceCommand {
    /// List workspaces as a tree of folders, most recently used first, with
    /// repository and git branch
    List {
        /// Only this folder (and the folders inside it)
        folder: Option<String>,
    },
    /// Show one workspace: folder, icon, color, layout, commands, repository, branch
    Show { name: String },
    /// Preview the built-in icons
    Icons,
    /// Preview the named colors
    Colors,
    /// List the pane layouts a workspace can save
    Layouts,
    /// Save a folder as a workspace (default: the current folder)
    Add {
        /// Workspace name: letters, digits, '-' and '_'
        name: String,
        /// Folder to save; defaults to the current folder
        dir: Option<PathBuf>,
        /// Put it in this folder of the workspace tree, such as work or work/clients
        /// (made if needed; see `cliws folder`)
        #[arg(long)]
        folder: Option<String>,
        /// Built-in icon name (see `ws icons`), or your own 1-8 characters / emoji
        #[arg(long)]
        icon: Option<String>,
        /// Color name (see `ws colors`) or #RRGGBB; colors the icon, name and tab
        #[arg(long)]
        color: Option<String>,
        /// Split the workspace's tab in the desktop window into panes (see `ws layouts`)
        #[arg(long, value_enum)]
        layout: Option<Layout>,
        /// What a pane runs: shell, a CLI (claude) or <cli>:<profile> (claude:work).
        /// Give one per pane, left to right then top to bottom, or none for all shells
        #[arg(long = "pane", value_name = "PROGRAM")]
        panes: Vec<Launch>,
    },
    /// Change a workspace's folder on disk, place in the tree, icon, color, layout or commands
    Set {
        name: String,
        /// Point it at another folder on disk
        #[arg(long)]
        dir: Option<PathBuf>,
        /// Move it to this folder of the workspace tree, such as work/clients
        #[arg(long, conflicts_with = "no_folder")]
        folder: Option<String>,
        /// Move it out of its folder, to the top level
        #[arg(long)]
        no_folder: bool,
        #[arg(long, conflicts_with = "no_icon")]
        icon: Option<String>,
        #[arg(long, conflicts_with = "no_color")]
        color: Option<String>,
        /// Remove the icon
        #[arg(long)]
        no_icon: bool,
        /// Remove the color
        #[arg(long)]
        no_color: bool,
        /// New pane layout (see `ws layouts`); without --pane every pane is a shell
        #[arg(long, value_enum, conflicts_with = "no_layout")]
        layout: Option<Layout>,
        /// What a pane runs: shell, a CLI (claude), <cli>:<profile> (claude:work) or a
        /// command saved in this workspace (run:dev).
        /// Give one per pane, left to right then top to bottom
        #[arg(long = "pane", value_name = "PROGRAM", conflicts_with = "no_layout")]
        panes: Vec<Launch>,
        /// Remove the layout: the workspace opens one plain shell again
        #[arg(long)]
        no_layout: bool,
        /// Save a command to start in this workspace, such as dev="npm run dev" (repeatable).
        /// Keys, tokens and passwords are refused, and so are the CLIs: they have profiles
        // Not parsed here: clap repeats what it can't parse, and that could be a token.
        #[arg(long = "command", value_name = "NAME=COMMAND")]
        commands: Vec<String>,
        /// Remove a saved command (repeatable), unless a pane of the layout runs it
        #[arg(long = "no-command", value_name = "NAME")]
        no_commands: Vec<String>,
    },
    /// Rename a workspace
    Rename { old: String, new: String },
    /// Forget a workspace (the folder itself is not touched)
    Rm { name: String },
    /// Print a workspace's folder
    Path { name: String },
    /// Open a plain shell in a workspace's folder: a new colored tab in
    /// Windows Terminal, or in this console with --here
    Open {
        name: String,
        /// Open the shell in this console instead of a new tab
        #[arg(long)]
        here: bool,
    },
}

#[derive(Debug, Subcommand)]
pub enum FolderCommand {
    /// List folders as a tree, with how many workspaces each holds
    List,
    /// Make a folder, such as work or work/clients (the ones above it too)
    Add {
        /// Folder path: names separated by '/'
        path: String,
        /// Color name (see `ws colors`) or #RRGGBB; folders inside it take it too
        #[arg(long)]
        color: Option<String>,
    },
    /// Change a folder's color
    Set {
        path: String,
        #[arg(long, conflicts_with = "no_color")]
        color: Option<String>,
        /// Remove its own color: it takes its parent's, or the default
        #[arg(long)]
        no_color: bool,
    },
    /// Rename or move a folder with everything in it (work/clients -> clients)
    Rename { old: String, new: String },
    /// Remove a folder; its workspaces and folders move up one level
    Rm { path: String },
    /// Show or set the color of folders without one of their own
    DefaultColor {
        /// Color name (see `ws colors`) or #RRGGBB; leave out to show the current one
        #[arg(conflicts_with = "none")]
        color: Option<String>,
        /// No default color: such folders use the normal text color
        #[arg(long)]
        none: bool,
    },
}

#[derive(Debug, Subcommand)]
pub enum ConfigCommand {
    /// Print where the config file is
    Path,
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::CommandFactory;

    #[test]
    fn cli_definition_is_valid() {
        Cli::command().debug_assert();
    }

    #[test]
    fn run_passes_args_after_double_dash() {
        let cli = Cli::try_parse_from(["cliws", "run", "claude", "--", "--resume", "x"]).unwrap();
        let Some(Command::Run(run)) = cli.command else {
            panic!("expected run")
        };
        assert_eq!(run.tool, Some(ToolId::Claude));
        assert_eq!(run.args, [OsString::from("--resume"), OsString::from("x")]);
    }

    #[test]
    fn no_command_means_the_desktop_app_and_tui_is_a_command() {
        let cli = Cli::try_parse_from(["cliws"]).unwrap();
        assert!(cli.command.is_none());
        let cli = Cli::try_parse_from(["cliws", "tui"]).unwrap();
        assert!(matches!(cli.command, Some(Command::Tui)));
    }

    fn ws(args: &[&str]) -> Result<WorkspaceCommand, clap::Error> {
        let cli = Cli::try_parse_from(["cliws", "ws"].iter().chain(args))?;
        let Some(Command::Workspace(ws)) = cli.command else {
            panic!("expected workspace")
        };
        Ok(ws.command)
    }

    #[test]
    fn ws_add_takes_a_layout_and_panes_in_order() {
        let command = ws(&[
            "add",
            "api",
            "--layout",
            "main-side",
            "--pane",
            "claude:work",
            "--pane",
            "shell",
            "--pane",
            "gemini",
        ])
        .unwrap();
        let WorkspaceCommand::Add { layout, panes, .. } = command else {
            panic!("expected add")
        };
        assert_eq!(layout, Some(Layout::MainSide));
        let labels: Vec<String> = panes.iter().map(Launch::label).collect();
        assert_eq!(labels, ["claude:work", "shell", "gemini"]);

        assert!(ws(&["add", "api", "--layout", "diagonal"]).is_err());
        assert!(ws(&["add", "api", "--pane", "bash"]).is_err());
        assert!(ws(&["add", "api", "--pane", "claude:bad name"]).is_err());
        assert!(matches!(ws(&["layouts"]), Ok(WorkspaceCommand::Layouts)));
    }

    #[test]
    fn ws_set_no_layout_conflicts_with_layout_and_panes() {
        let WorkspaceCommand::Set {
            no_layout,
            layout,
            panes,
            ..
        } = ws(&["set", "api", "--no-layout"]).unwrap()
        else {
            panic!("expected set")
        };
        assert!(no_layout && layout.is_none() && panes.is_empty());
        assert!(ws(&["set", "api", "--no-layout", "--layout", "grid"]).is_err());
        assert!(ws(&["set", "api", "--no-layout", "--pane", "shell"]).is_err());
        assert!(ws(&["set", "api", "--pane", "codex", "--pane", "shell"]).is_ok());
    }

    #[test]
    fn ws_is_an_alias_for_workspace() {
        let cli = Cli::try_parse_from(["cliws", "ws", "rename", "a", "b"]).unwrap();
        let Some(Command::Workspace(ws)) = cli.command else {
            panic!("expected workspace")
        };
        assert!(matches!(ws.command, WorkspaceCommand::Rename { .. }));
    }
}
