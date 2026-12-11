//! Command-line interface. Only commands that actually work are listed here;
//! later milestones add the TUI, `history`, `resume` and `sync`.

use std::ffi::OsString;
use std::path::PathBuf;

use clap::{Args, Parser, Subcommand};

use crate::adapters::ToolId;
use crate::profiles::parse_env_pair;

#[derive(Debug, Parser)]
#[command(
    name = "termdock",
    version,
    about = "Manage the terminals you run AI coding CLIs in",
    long_about = "termdock launches and organizes the real AI coding CLIs \
                  (Claude Code, Copilot CLI, Gemini CLI, Codex CLI). \
                  It never replaces them, never calls a model API, and never \
                  touches their login credentials.\n\n\
                  Run `termdock` with no command to open the termdock window: \
                  your workspaces on the left, sessions as tabs, git status in the corner. \
                  `termdock tui` opens the same thing inside this terminal."
)]
pub struct Cli {
    /// Leave out to open the termdock desktop window.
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
    /// termdock's own config file
    #[command(subcommand)]
    Config(ConfigCommand),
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
    #[arg(long = "env", value_parser = parse_env_pair)]
    pub env: Vec<(String, String)>,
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
    /// List workspaces, most recently used first, with repository and git branch
    List,
    /// Show one workspace: folder, icon, color, repository, branch
    Show { name: String },
    /// Preview the built-in icons
    Icons,
    /// Preview the named colors
    Colors,
    /// Save a folder as a workspace (default: the current folder)
    Add {
        /// Workspace name: letters, digits, '-' and '_'
        name: String,
        /// Folder to save; defaults to the current folder
        dir: Option<PathBuf>,
        /// Built-in icon name (see `ws icons`), or your own 1-8 characters / emoji
        #[arg(long)]
        icon: Option<String>,
        /// Color name (see `ws colors`) or #RRGGBB; colors the icon, name and tab
        #[arg(long)]
        color: Option<String>,
    },
    /// Change a workspace's folder, icon or color
    Set {
        name: String,
        #[arg(long)]
        dir: Option<PathBuf>,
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
pub enum ConfigCommand {
    /// Print where termdock's config file is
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
        let cli =
            Cli::try_parse_from(["termdock", "run", "claude", "--", "--resume", "x"]).unwrap();
        let Some(Command::Run(run)) = cli.command else {
            panic!("expected run")
        };
        assert_eq!(run.tool, Some(ToolId::Claude));
        assert_eq!(run.args, [OsString::from("--resume"), OsString::from("x")]);
    }

    #[test]
    fn no_command_means_the_desktop_app_and_tui_is_a_command() {
        let cli = Cli::try_parse_from(["termdock"]).unwrap();
        assert!(cli.command.is_none());
        let cli = Cli::try_parse_from(["termdock", "tui"]).unwrap();
        assert!(matches!(cli.command, Some(Command::Tui)));
    }

    #[test]
    fn ws_is_an_alias_for_workspace() {
        let cli = Cli::try_parse_from(["termdock", "ws", "rename", "a", "b"]).unwrap();
        let Some(Command::Workspace(ws)) = cli.command else {
            panic!("expected workspace")
        };
        assert!(matches!(ws.command, WorkspaceCommand::Rename { .. }));
    }
}
