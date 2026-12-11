//! `termdock run`: start the real CLI with a profile applied.
//!
//! termdock only sets up the process (binary, args, env, cwd). The tool gets
//! the console to itself, and everything the user types goes straight to it.
//! termdock never adds a key or token: the tool logs in by itself.

use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, Result, bail, ensure};
use serde::{Deserialize, Serialize};

use crate::adapters::{self, Adapter, ToolId};
use crate::config::{Config, Profile};
use crate::detect;
use crate::paths::Paths;
use crate::pty::SpawnSpec;
use crate::workspaces;

/// What a terminal session runs: a plain shell, or a CLI (optionally with a profile).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Launch {
    Shell,
    Tool {
        tool: ToolId,
        #[serde(default)]
        profile: Option<String>,
    },
}

impl Launch {
    /// "shell", "claude", "claude:work"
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
        }
    }
}

/// What to start for `launch` in `dir`, for a terminal session (TUI tab or
/// desktop tab). The folder always wins over a profile's `cwd`. Shells get
/// `TERMDOCK_WORKSPACE` when they belong to a workspace.
pub fn session_spec(
    paths: &Paths,
    config: &Config,
    dir: &Path,
    workspace: Option<&str>,
    launch: &Launch,
) -> Result<SpawnSpec> {
    let mut env: Vec<(String, OsString)> = Vec::new();
    if let Some(name) = workspace {
        env.push(("TERMDOCK_WORKSPACE".to_owned(), name.into()));
    }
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
            bail!("say which CLI to run, e.g. `termdock run claude`, or pick one with --profile")
        }
    };
    let adapter = adapters::get(tool);
    let program = find(adapter.as_ref()).with_context(|| {
        format!(
            "{} isn't installed or isn't on PATH; run `termdock doctor`",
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
    // The child owns the console now. Ctrl+C is meant for it, so termdock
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

/// `termdock run [TOOL] [--profile P] [--workspace W] [-- ARGS]`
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

    fn found(adapter: &dyn Adapter) -> Option<PathBuf> {
        Some(PathBuf::from(format!("/bin/{}", adapter.binary_name())))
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
        assert!(err.to_string().contains("termdock doctor"), "{err}");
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
}
