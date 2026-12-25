//! `cliws run`: start the real CLI with a profile applied.
//!
//! CLI Workspaces only sets up the process (binary, args, env, cwd). The tool gets
//! the console to itself, and everything the user types goes straight to it.
//! CLI Workspaces never adds a key or token: the tool logs in by itself.

use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::str::FromStr;

use anyhow::{Context, Result, bail, ensure};
use serde::{Deserialize, Serialize};

use crate::adapters::{self, Adapter, ToolId};
use crate::config::{Config, ConfigError, Profile, validate_command_name, validate_profile_name};
use crate::detect;
use crate::history::{SavedSession, Start, without_codes};
use crate::paths::Paths;
use crate::pty::{SpawnSpec, shell};
use crate::workspaces;

/// What a terminal session runs: a plain shell, a CLI (optionally with a
/// profile), or a command saved in the workspace.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Launch {
    Shell,
    Tool {
        tool: ToolId,
        #[serde(default)]
        profile: Option<String>,
    },
    /// By its name only: the command line is looked up in the config when it starts.
    Command {
        name: String,
    },
}

impl Launch {
    /// "shell", "claude", "claude:work", "run:dev"
    pub fn label(&self) -> String {
        match self {
            Launch::Shell => "shell".to_owned(),
            Launch::Tool {
                tool,
                profile: None,
            } => tool.to_string(),
            Launch::Tool {
                tool,
                profile: Some(profile),
            } => format!("{tool}:{profile}"),
            Launch::Command { name } => format!("run:{name}"),
        }
    }
}

#[derive(Debug, thiserror::Error, PartialEq)]
pub enum BadLaunch {
    #[error(
        "{0:?} isn't something CLI Workspaces can start: use shell, a CLI ({tools}), \
         <cli>:<profile> such as claude:work, or run:<command> for a command saved in the \
         workspace",
        tools = tool_names()
    )]
    Unknown(String),
    #[error(transparent)]
    BadProfile(#[from] ConfigError),
}

fn tool_names() -> String {
    adapters::all()
        .iter()
        .map(|adapter| adapter.id().as_str())
        .collect::<Vec<_>>()
        .join(", ")
}

/// The inverse of [`Launch::label`]: "shell", "claude", "claude:work", "run:dev".
/// Only the profile's or command's name is checked here, not that it exists.
impl FromStr for Launch {
    type Err = BadLaunch;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        if text == "shell" {
            return Ok(Launch::Shell);
        }
        if let Some(name) = text.strip_prefix("run:") {
            validate_command_name(name)?;
            return Ok(Launch::Command {
                name: name.to_owned(),
            });
        }
        let (tool, profile) = match text.split_once(':') {
            Some((tool, profile)) => (tool, Some(profile)),
            None => (text, None),
        };
        let tool = adapters::all()
            .iter()
            .map(|adapter| adapter.id())
            .find(|id| id.as_str() == tool)
            .ok_or_else(|| BadLaunch::Unknown(text.to_owned()))?;
        if let Some(profile) = profile {
            validate_profile_name(profile)?;
        }
        Ok(Launch::Tool {
            tool,
            profile: profile.map(str::to_owned),
        })
    }
}

/// What to start for `launch` in `dir`, for a terminal session (TUI tab or
/// desktop tab). The folder always wins over a profile's `cwd`. Shells get
/// `CLIWS_WORKSPACE` when they belong to a workspace.
pub fn session_spec(
    paths: &Paths,
    config: &Config,
    dir: &Path,
    workspace: Option<&str>,
    launch: &Launch,
) -> Result<SpawnSpec> {
    let mut env = workspace_env(workspace);
    match launch {
        Launch::Shell => Ok(SpawnSpec {
            program: workspaces::shell_program(config, paths)?,
            args: Vec::new(),
            cwd: dir.to_path_buf(),
            env,
        }),
        Launch::Tool { tool, profile } => {
            let profile = profile
                .as_deref()
                .map(|name| config.profile(name).map(|p| (name, p)))
                .transpose()?;
            let plan = plan(Some(*tool), profile, &[], |adapter| {
                detect::find_binary(adapter.binary_name(), paths)
            })?;
            if let Some(dir) = profile.and_then(|(_, p)| p.config_dir.as_ref()) {
                // First run with a new config dir: the tool runs its own login inside it.
                fs::create_dir_all(dir).with_context(|| format!("creating {}", dir.display()))?;
            }
            env.extend(plan.env);
            Ok(SpawnSpec {
                program: plan.program,
                args: plan.args,
                cwd: dir.to_path_buf(),
                env,
            })
        }
        Launch::Command { name } => {
            let workspace = workspace.with_context(|| {
                format!(
                    "{} is a command of a workspace, and this isn't one",
                    launch.label()
                )
            })?;
            let line = config.command(workspace, name)?;
            let shell = workspaces::shell_program(config, paths)?;
            Ok(shell::run_line(shell, line, dir, env))
        }
    }
}

/// Everything needed to start one tool process.
#[derive(Debug)]
pub struct LaunchSpec {
    pub tool: ToolId,
    pub profile: Option<String>,
    pub program: PathBuf,
    pub args: Vec<OsString>,
    pub cwd: Option<PathBuf>,
    /// Plain, non-secret env vars from the profile, including a config-dir override.
    pub env: Vec<(String, OsString)>,
}

impl LaunchSpec {
    pub fn command(&self) -> Command {
        let mut command = Command::new(&self.program);
        command.args(&self.args);
        if let Some(cwd) = &self.cwd {
            command.current_dir(cwd);
        }
        for (key, value) in &self.env {
            command.env(key, value);
        }
        command
    }
}

/// Work out what to start. `find` locates a tool's binary; it's passed in so
/// tests don't depend on PATH.
pub fn plan(
    tool: Option<ToolId>,
    profile: Option<(&str, &Profile)>,
    extra_args: &[OsString],
    find: impl Fn(&dyn Adapter) -> Option<PathBuf>,
) -> Result<LaunchSpec> {
    let tool = match (tool, profile) {
        (Some(tool), Some((name, profile))) if tool != profile.tool => {
            bail!("profile {name:?} is for {}, not {tool}", profile.tool)
        }
        (_, Some((_, profile))) => profile.tool,
        (Some(tool), None) => tool,
        (None, None) => {
            bail!("say which CLI to run, e.g. `cliws run claude`, or pick one with --profile")
        }
    };
    let adapter = adapters::get(tool);
    let program = find(adapter.as_ref()).with_context(|| {
        format!(
            "{} isn't installed or isn't on PATH; run `cliws doctor`",
            adapter.binary_name()
        )
    })?;

    let mut spec = LaunchSpec {
        tool,
        profile: profile.map(|(name, _)| name.to_owned()),
        program,
        args: Vec::new(),
        cwd: None,
        env: Vec::new(),
    };

    if let Some((name, profile)) = profile {
        profile.validate(name)?;
        spec.args.extend(profile.args.iter().map(OsString::from));
        spec.cwd.clone_from(&profile.cwd);
        spec.env.extend(
            profile
                .env
                .iter()
                .map(|(key, value)| (key.clone(), OsString::from(value))),
        );
        if let Some(dir) = &profile.config_dir {
            let var = adapter
                .config_dir_var()
                .with_context(|| format!("{tool} has no config-dir override"))?;
            spec.env
                .push((var.to_owned(), dir.clone().into_os_string()));
        }
    }
    spec.args.extend(extra_args.iter().cloned());
    Ok(spec)
}

/// Work out how to go on with a saved session: its tool's own resume, in the
/// directory it belongs to, with the profile it was found through. `find` is
/// the one of [`plan`]. The error says what is missing.
pub fn resume_plan(
    session: &SavedSession,
    find: impl Fn(&dyn Adapter) -> Option<PathBuf>,
) -> Result<LaunchSpec> {
    let adapter = adapters::get(session.tool);
    let name = adapter.display_name();
    // An id is the name of a file, which can be anything.
    ensure!(
        is_plain_id(&session.id),
        "{name} can't resume a saved session with the id {:?}",
        session.id
    );
    ensure!(
        adapter.resumes_saved_sessions(),
        "CLI Workspaces can't resume the saved sessions of {name} yet"
    );
    let Some(args) = adapter.resume_spec(session) else {
        bail!("CLI Workspaces can't resume this saved session of {name}")
    };
    let Some(dir) = &session.dir else {
        bail!("{name}'s file doesn't say which folder on disk this saved session belongs to")
    };
    ensure!(
        dir.is_absolute() && dir.is_dir(),
        "the folder on disk this saved session belongs to isn't there anymore: {}",
        without_codes(&dir.to_string_lossy())
    );
    let start = match &session.starts[..] {
        [] => None,
        [start] => Some(start),
        several => bail!("{}", which_start(several, adapter.as_ref(), &args, dir)),
    };
    let profile = start.and_then(|start| start.profile.as_ref());
    let profile = profile.map(|(name, profile)| (name.as_str(), profile));
    let mut spec = plan(Some(session.tool), profile, &args, find)?;
    spec.cwd = Some(dir.clone());
    let config_dir = start.and_then(|start| start.config_dir.as_ref());
    if let Some((var, dir)) = config_dir.and_then(|dir| adapter.env_for_config_dir(dir)) {
        spec.env.retain(|(key, _)| !key.eq_ignore_ascii_case(var));
        spec.env.push((var.to_owned(), dir.into()));
    }
    Ok(spec)
}

/// What to say when several ways to start the tool share the config dir a saved
/// session is in. They may be different accounts, so the user picks one by hand.
fn which_start(starts: &[Start], adapter: &dyn Adapter, args: &[OsString], dir: &Path) -> String {
    let tool = adapter.id();
    let labels: Vec<String> = starts.iter().map(|start| start.label(tool)).collect();
    let args: Vec<_> = args.iter().map(|arg| arg.to_string_lossy()).collect();
    let args = args.join(" ");
    let commands = starts.iter().map(|start| match &start.profile {
        Some((name, _)) => format!("\n  cliws run {tool} -p {name} -- {args}"),
        None => format!("\n  cliws run {tool} -- {args}"),
    });
    format!(
        "{} of your ways to start {} share the config folder this saved session is in: {}. \
         CLI Workspaces doesn't choose between them for you. Go to {} and run the one you \
         mean:\n{}",
        starts.len(),
        adapter.display_name(),
        labels.join(", "),
        without_codes(&dir.to_string_lossy()),
        commands.collect::<String>()
    )
}

/// What to start in a terminal session (a tab or a pane) to go on with a saved
/// session: [`resume_plan`], for one that may belong to a workspace.
pub fn resume_session_spec(
    paths: &Paths,
    workspace: Option<&str>,
    session: &SavedSession,
) -> Result<SpawnSpec> {
    let plan = resume_plan(session, |adapter| {
        detect::find_binary(adapter.binary_name(), paths)
    })?;
    let mut env = workspace_env(workspace);
    env.extend(plan.env);
    Ok(SpawnSpec {
        program: plan.program,
        args: plan.args,
        cwd: plan.cwd.unwrap_or_else(|| paths.cwd.clone()),
        env,
    })
}

/// How a program in a terminal session knows its workspace.
fn workspace_env(workspace: Option<&str>) -> Vec<(String, OsString)> {
    let name = workspace.map(|name| ("CLIWS_WORKSPACE".to_owned(), name.into()));
    name.into_iter().collect()
}

/// Whether `id` can be an argument of any program: never taken for an option,
/// and nothing `cmd.exe` acts on when the program is a batch file.
fn is_plain_id(id: &str) -> bool {
    id.starts_with(|c: char| c.is_ascii_alphanumeric())
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

/// Start the tool and wait for it. Returns its exit code.
pub fn run(spec: &LaunchSpec) -> Result<i32> {
    if let Some(cwd) = &spec.cwd {
        ensure!(
            cwd.is_dir(),
            "start directory {} doesn't exist",
            cwd.display()
        );
    }
    tracing::info!(
        tool = %spec.tool,
        profile = ?spec.profile,
        program = %spec.program.display(),
        "launching"
    );
    wait_for(spec.command(), spec.tool.as_str())
}

/// Run a child that takes over this console, wait for it, and return its exit code.
pub fn wait_for(mut command: Command, what: &str) -> Result<i32> {
    // The child owns the console now. Ctrl+C is meant for it, so CLI Workspaces
    // must not exit and leave it running on its own.
    if let Err(err) = ctrlc::set_handler(|| {}) {
        tracing::warn!(%err, "could not ignore Ctrl+C");
    }
    let status = command
        .status()
        .with_context(|| format!("starting {what}"))?;
    tracing::info!(what, ?status, "exited");
    Ok(status.code().unwrap_or(1))
}

/// `cliws run [TOOL] [--profile P] [--workspace W] [-- ARGS]`
pub fn cmd(
    paths: &Paths,
    tool: Option<ToolId>,
    profile_name: Option<&str>,
    workspace_name: Option<&str>,
    extra_args: &[OsString],
) -> Result<i32> {
    let config = Config::load(&paths.config_file())?;
    let profile = profile_name
        .map(|name| config.profile(name).map(|profile| (name, profile)))
        .transpose()?;
    let mut spec = plan(tool, profile, extra_args, |adapter| {
        detect::find_binary(adapter.binary_name(), paths)
    })?;
    if let Some(name) = workspace_name {
        // A workspace given on the command line wins over a profile's cwd.
        spec.cwd = Some(config.workspace(name)?.dir.clone());
        crate::workspaces::mark_used(paths, name);
    }
    if let Some(dir) = profile.and_then(|(_, profile)| profile.config_dir.as_ref()) {
        // First run with a new config dir: the tool runs its own login inside it.
        fs::create_dir_all(dir).with_context(|| format!("creating {}", dir.display()))?;
    }
    run(&spec)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Workspace;

    fn found(adapter: &dyn Adapter) -> Option<PathBuf> {
        Some(PathBuf::from(format!("/bin/{}", adapter.binary_name())))
    }

    #[test]
    fn launch_labels_parse_back() {
        let cases = [
            ("shell", Launch::Shell),
            (
                "claude",
                Launch::Tool {
                    tool: ToolId::Claude,
                    profile: None,
                },
            ),
            (
                "gemini:home_2",
                Launch::Tool {
                    tool: ToolId::Gemini,
                    profile: Some("home_2".into()),
                },
            ),
        ];
        for (text, launch) in cases {
            assert_eq!(text.parse::<Launch>(), Ok(launch.clone()));
            assert_eq!(launch.label(), text);
        }
    }

    #[test]
    fn launch_parsing_rejects_unknown_tools_and_bad_profile_names() {
        for text in ["", "bash", "Claude", "shell:x", ":work"] {
            let err = text.parse::<Launch>().unwrap_err();
            assert!(matches!(err, BadLaunch::Unknown(_)), "{text:?}: {err}");
            assert!(err.to_string().contains("claude, copilot"), "{err}");
        }
        for text in ["claude:", "claude:has space", "codex:a:b"] {
            let err = text.parse::<Launch>().unwrap_err();
            assert!(matches!(err, BadLaunch::BadProfile(_)), "{text:?}: {err}");
        }
    }

    #[test]
    fn a_saved_command_is_written_as_run_and_its_name() {
        let dev = Launch::Command { name: "dev".into() };
        assert_eq!(dev.label(), "run:dev");
        assert_eq!("run:dev".parse::<Launch>(), Ok(dev.clone()));
        assert_eq!(
            serde_json::to_value(&dev).unwrap(),
            serde_json::json!({"kind": "command", "name": "dev"})
        );
        for text in ["run:", "run:npm run dev"] {
            let err = text.parse::<Launch>().unwrap_err().to_string();
            assert!(err.contains("command name"), "{text:?}: {err}");
        }
        assert!(matches!(
            "run".parse::<Launch>(),
            Err(BadLaunch::Unknown(_))
        ));
    }

    #[test]
    fn a_saved_command_runs_in_the_users_shell_in_the_workspace() {
        let tmp = tempfile::tempdir().unwrap();
        let paths = Paths::under(tmp.path());
        let shell = tmp.path().join("zsh");
        fs::write(&shell, "").unwrap();
        let mut config = Config::default();
        config.tui.shell = Some(shell.display().to_string());
        let mut api = Workspace::new(tmp.path().to_path_buf());
        api.commands.insert("dev".into(), "npm run dev".into());
        config.workspaces.insert("api".into(), api);

        let spec = |workspace: Option<&str>, name: &str| {
            let launch = Launch::Command { name: name.into() };
            session_spec(&paths, &config, tmp.path(), workspace, &launch)
        };
        let dev = spec(Some("api"), "dev").unwrap();
        assert_eq!(dev.program, shell);
        assert_eq!(dev.args, ["-c", "npm run dev"].map(OsString::from));
        assert_eq!(dev.cwd, tmp.path());
        assert!(
            dev.env
                .contains(&("CLIWS_WORKSPACE".to_owned(), "api".into()))
        );

        // It says so when the command was removed, and outside a workspace there are none.
        let err = spec(Some("api"), "test").unwrap_err().to_string();
        assert!(
            err.contains(r#"workspace "api" has no command "test""#),
            "{err}"
        );
        let err = spec(None, "dev").unwrap_err().to_string();
        assert!(err.contains("run:dev is a command of a workspace"), "{err}");
    }

    #[test]
    fn launch_json_stays_tagged() {
        let launch: Launch = "claude:work".parse().unwrap();
        assert_eq!(
            serde_json::to_value(&launch).unwrap(),
            serde_json::json!({"kind": "tool", "tool": "claude", "profile": "work"})
        );
        assert_eq!(
            serde_json::to_value(Launch::Shell).unwrap(),
            serde_json::json!({"kind": "shell"})
        );
    }

    #[test]
    fn needs_a_tool_or_a_profile() {
        let err = plan(None, None, &[], found).unwrap_err();
        assert!(err.to_string().contains("say which CLI"));
    }

    #[test]
    fn plain_run_uses_the_tool_binary_and_passes_args_through() {
        let extra = [OsString::from("--resume"), OsString::from("abc")];
        let spec = plan(Some(ToolId::Claude), None, &extra, found).unwrap();
        assert_eq!(spec.program, PathBuf::from("/bin/claude"));
        assert_eq!(spec.args, extra);
        assert!(spec.env.is_empty());
    }

    #[test]
    fn missing_binary_points_at_doctor() {
        let err = plan(Some(ToolId::Codex), None, &[], |_| None).unwrap_err();
        assert!(err.to_string().contains("cliws doctor"), "{err}");
    }

    #[test]
    fn profile_for_another_tool_is_an_error() {
        let profile = Profile::new(ToolId::Gemini);
        let err = plan(Some(ToolId::Claude), Some(("home", &profile)), &[], found).unwrap_err();
        assert!(err.to_string().contains("is for gemini"), "{err}");
    }

    #[test]
    fn profile_sets_args_cwd_env_and_config_dir() {
        let mut profile = Profile::new(ToolId::Claude);
        profile.args = vec!["--verbose".into()];
        profile.cwd = Some(PathBuf::from("D:/work"));
        profile.config_dir = Some(PathBuf::from("D:/claude-work"));
        profile.env.insert("FOO".into(), "bar".into());

        let extra = [OsString::from("-c")];
        let spec = plan(None, Some(("work", &profile)), &extra, found).unwrap();

        assert_eq!(spec.tool, ToolId::Claude);
        assert_eq!(
            spec.args,
            [OsString::from("--verbose"), OsString::from("-c")]
        );
        assert_eq!(spec.cwd, Some(PathBuf::from("D:/work")));
        assert!(spec.env.contains(&("FOO".into(), "bar".into())));
        assert!(
            spec.env
                .contains(&("CLAUDE_CONFIG_DIR".into(), "D:/claude-work".into()))
        );
    }

    #[test]
    fn a_profile_with_a_secret_is_refused_at_launch() {
        let mut profile = Profile::new(ToolId::Claude);
        profile
            .env
            .insert("ANTHROPIC_API_KEY".into(), "sk-ant-x".into());
        assert!(plan(None, Some(("work", &profile)), &[], found).is_err());
    }

    fn saved(id: &str, dir: Option<&Path>) -> SavedSession {
        SavedSession {
            tool: ToolId::Claude,
            id: id.to_owned(),
            name: Some("Fix the login test".to_owned()),
            prompt: None,
            dir: dir.map(Path::to_path_buf),
            used: 0,
            changed: 0,
            starts: Vec::new(),
        }
    }

    #[test]
    fn resuming_starts_the_tools_own_resume_in_the_sessions_directory() {
        let tmp = tempfile::tempdir().unwrap();
        let id = "0a000000-0000-4000-8000-000000000001";
        let spec = resume_plan(&saved(id, Some(tmp.path())), found).unwrap();
        assert_eq!(spec.tool, ToolId::Claude);
        assert_eq!(spec.program, PathBuf::from("/bin/claude"));
        assert_eq!(spec.args, ["--resume", id].map(OsString::from));
        assert_eq!(spec.cwd.as_deref(), Some(tmp.path()));
        assert_eq!((spec.profile, spec.env), (None, Vec::new()));
    }

    /// One way to start Claude Code with the config dir `dir`.
    fn start(profile: Option<(&str, Profile)>, dir: &str) -> Start {
        Start {
            profile: profile.map(|(name, profile)| (name.to_owned(), profile)),
            config_dir: Some(dir.into()),
        }
    }

    #[test]
    fn resuming_uses_the_profile_it_was_found_through() {
        let tmp = tempfile::tempdir().unwrap();
        let mut profile = Profile::new(ToolId::Claude);
        profile.args = vec!["--verbose".into()];
        profile.cwd = Some(PathBuf::from("D:/work"));
        // Relative: another directory once the tool starts in the session's.
        profile
            .env
            .insert("CLAUDE_CONFIG_DIR".into(), "claude-work".into());
        profile.env.insert("FOO".into(), "bar".into());
        let session = SavedSession {
            starts: vec![start(Some(("work", profile)), "D:/work/claude-work")],
            ..saved("0a1b", Some(tmp.path()))
        };
        let spec = resume_plan(&session, found).unwrap();
        assert_eq!(spec.profile.as_deref(), Some("work"));
        assert_eq!(
            spec.args,
            ["--verbose", "--resume", "0a1b"].map(OsString::from)
        );
        assert_eq!(spec.cwd.as_deref(), Some(tmp.path()));
        assert_eq!(
            spec.env,
            [
                ("FOO".to_owned(), "bar".into()),
                ("CLAUDE_CONFIG_DIR".to_owned(), "D:/work/claude-work".into()),
            ]
        );
    }

    #[test]
    fn resuming_never_chooses_between_ways_to_start_that_share_a_config_dir() {
        let tmp = tempfile::tempdir().unwrap();
        let session = |starts: Vec<Start>| SavedSession {
            starts,
            ..saved("0a1b", Some(tmp.path()))
        };
        let work = || start(Some(("work", Profile::new(ToolId::Claude))), "/work");
        let home = start(Some(("home", Profile::new(ToolId::Claude))), "/work");
        let refused = |starts| {
            let err = resume_plan(&session(starts), found).unwrap_err();
            err.to_string()
        };
        let err = refused(vec![home, work()]);
        for text in [
            "Claude Code",
            &tmp.path().display().to_string(),
            "cliws run claude -p home -- --resume 0a1b",
            "cliws run claude -p work -- --resume 0a1b",
        ] {
            assert!(err.contains(text), "no {text:?} in: {err}");
        }
        assert!(!err.contains("cliws run claude -- "), "{err}");

        // The usual place is another account's too, so it isn't a default.
        let err = refused(vec![start(None, "/work"), work()]);
        for text in [
            "cliws run claude -- --resume 0a1b",
            "cliws run claude -p work -- --resume 0a1b",
        ] {
            assert!(err.contains(text), "no {text:?} in: {err}");
        }
    }

    #[test]
    fn a_resumed_terminal_session_runs_in_the_saved_directory_and_knows_its_workspace() {
        let tmp = tempfile::tempdir().unwrap();
        let paths = Paths::under(tmp.path());
        let shop = tmp.path().join("shop");
        fs::create_dir_all(&shop).unwrap();
        let session = saved("0a1b", Some(&shop));
        let err = resume_session_spec(&paths, None, &session).unwrap_err();
        assert!(err.to_string().contains("claude isn't installed"), "{err}");

        let bin = tmp.path().join("bin");
        fs::create_dir_all(&bin).unwrap();
        let program = bin.join(if cfg!(windows) {
            "claude.exe"
        } else {
            "claude"
        });
        fs::write(&program, "").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&program, fs::Permissions::from_mode(0o755)).unwrap();
        }
        let spec = resume_session_spec(&paths, Some("api"), &session).unwrap();
        assert_eq!(spec.program.file_stem(), program.file_stem());
        assert_eq!(spec.args, ["--resume", "0a1b"].map(OsString::from));
        assert_eq!(spec.cwd, shop);
        assert_eq!(spec.env, [("CLIWS_WORKSPACE".to_owned(), "api".into())]);
        let without = resume_session_spec(&paths, None, &session).unwrap();
        assert!(without.env.is_empty());

        // The profile's account, not the one the tool uses anyway.
        let work = SavedSession {
            starts: vec![start(Some(("work", Profile::new(ToolId::Claude))), "/work")],
            ..session
        };
        let spec = resume_session_spec(&paths, Some("api"), &work).unwrap();
        assert_eq!(
            spec.env,
            [
                ("CLIWS_WORKSPACE".to_owned(), "api".into()),
                ("CLAUDE_CONFIG_DIR".to_owned(), "/work".into()),
            ]
        );
    }

    #[test]
    fn resuming_says_which_directory_is_gone() {
        let tmp = tempfile::tempdir().unwrap();
        let gone = tmp.path().join("shop");
        let refused = |dir: Option<&Path>| {
            let err = resume_plan(&saved("0a1b", dir), found).unwrap_err();
            err.to_string()
        };
        let err = refused(Some(&gone));
        assert!(err.contains(&gone.display().to_string()), "{err}");
        assert!(err.contains("isn't there anymore"), "{err}");
        // A file there now isn't the directory either.
        std::fs::write(&gone, "").unwrap();
        assert!(refused(Some(&gone)).contains("isn't there anymore"));
        // Never whatever directory cliws happens to be in.
        assert!(refused(Some(Path::new("."))).contains("isn't there anymore"));
        assert!(refused(None).contains("doesn't say"));
        // What a tool saved can't control the terminal.
        let err = refused(Some(&tmp.path().join("a\u{1b}[2Jb")));
        assert!(err.contains("a[2Jb") && !err.contains('\u{1b}'), "{err:?}");
    }

    #[test]
    fn resuming_says_which_cli_is_missing() {
        let tmp = tempfile::tempdir().unwrap();
        let err = resume_plan(&saved("0a1b", Some(tmp.path())), |_| None).unwrap_err();
        assert!(err.to_string().contains("claude isn't installed"), "{err}");
    }

    #[test]
    fn resuming_is_refused_for_a_cli_that_has_no_way_to() {
        let tmp = tempfile::tempdir().unwrap();
        let session = SavedSession {
            tool: ToolId::Codex,
            ..saved("0a1b", Some(tmp.path()))
        };
        let err = resume_plan(&session, found).unwrap_err().to_string();
        assert!(
            err.contains("can't resume") && err.contains("Codex CLI"),
            "{err}"
        );
    }

    #[test]
    fn an_id_never_turns_into_an_option_or_a_command() {
        let tmp = tempfile::tempdir().unwrap();
        let bad = [
            "",
            "-p",
            "--dangerously-skip-permissions",
            "a b",
            "a&calc",
            "a%PATH%",
            "a\"b",
            "../a",
            "é",
        ];
        for id in bad {
            let err = resume_plan(&saved(id, Some(tmp.path())), found).unwrap_err();
            assert!(err.to_string().contains("can't resume"), "{id:?}: {err}");
        }
    }
}
