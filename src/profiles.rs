//! `cliws profile ...`: manage launch profiles.
//!
//! A profile holds only non-secret settings: tool, start folder, config
//! folder, args and plain env vars. CLI Workspaces never stores keys or tokens.

use std::collections::BTreeMap;
use std::path::PathBuf;

use anyhow::{Result, bail, ensure};

use crate::adapters::{self, ToolId};
use crate::config::{Config, ConfigFile, Profile, validate_profile_name};
use crate::paths::Paths;

pub fn list(paths: &Paths) -> Result<()> {
    let config = Config::load(&paths.config_file())?;
    if config.profiles.is_empty() {
        println!("No profiles yet. Add one with `cliws profile add <name> --tool claude`.");
        return Ok(());
    }
    let width = config.profiles.keys().map(String::len).max().unwrap_or(0);
    for (name, profile) in &config.profiles {
        let mut details = Vec::new();
        if let Some(cwd) = &profile.cwd {
            details.push(format!("cwd {}", cwd.display()));
        }
        if let Some(dir) = &profile.config_dir {
            details.push(format!("config {}", dir.display()));
        }
        println!(
            "{name:width$}  {:8} {}",
            profile.tool.as_str(),
            details.join("  ")
        );
    }
    Ok(())
}

pub fn show(paths: &Paths, name: &str) -> Result<()> {
    let config = Config::load(&paths.config_file())?;
    let profile = config.profile(name)?;
    // Nest it the way config.toml does, so sub-tables print as [profiles.<name>.env].
    let nested = BTreeMap::from([("profiles", BTreeMap::from([(name, profile)]))]);
    print!("{}", toml::to_string(&nested)?);
    Ok(())
}

pub struct AddOptions {
    pub tool: ToolId,
    pub cwd: Option<PathBuf>,
    pub config_dir: Option<PathBuf>,
    pub env: Vec<(String, String)>,
    pub args: Vec<String>,
    pub force: bool,
}

pub fn add(paths: &Paths, name: &str, options: AddOptions) -> Result<()> {
    validate_profile_name(name)?;
    let existing = Config::load(&paths.config_file())?;
    ensure!(
        options.force || !existing.profiles.contains_key(name),
        "profile {name:?} already exists; use --force to replace it"
    );

    let absolute = |path: PathBuf| std::path::absolute(&path).unwrap_or(path);
    let mut profile = Profile::new(options.tool);
    profile.cwd = options.cwd.map(absolute);
    profile.config_dir = options.config_dir.map(absolute);
    profile.env = options.env.into_iter().collect::<BTreeMap<_, _>>();
    profile.args = options.args;

    let mut file = ConfigFile::open(&paths.config_file())?;
    file.set_profile(name, &profile)?;
    file.save()?;
    println!("Saved profile {name:?} ({}).", profile.tool);
    if let Some(var) = profile
        .config_dir
        .as_ref()
        .and_then(|_| adapters::get(profile.tool).config_dir_var())
    {
        println!(
            "It uses its own config folder via {var}. The first `cliws run --profile {name}` \
             will ask you to log in through {}'s own login.",
            profile.tool
        );
    }
    Ok(())
}

pub fn remove(paths: &Paths, name: &str) -> Result<()> {
    let config = Config::load(&paths.config_file())?;
    config.profile(name)?;
    let mut file = ConfigFile::open(&paths.config_file())?;
    file.remove_profile(name);
    file.save()?;
    println!("Removed profile {name:?}.");
    let users = config.workspaces_using_profile(name);
    if !users.is_empty() {
        println!(
            "Note: workspaces with a pane that starts it: {}. Those panes won't start until you \
             change them with `cliws ws set <name> --pane ...`.",
            users.join(", ")
        );
    }
    Ok(())
}

/// Parse `KEY=VALUE` for `--env`. Its errors don't repeat the text: with the
/// name forgotten, it's only the value, which may be a token.
pub fn parse_env_pair(text: &str) -> Result<(String, String)> {
    match text.split_once('=') {
        Some((key, value)) if !key.trim().is_empty() => {
            Ok((key.trim().to_owned(), value.to_owned()))
        }
        _ => bail!("--env needs a name and a value: --env NODE_OPTIONS=--no-warnings"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn options(tool: ToolId, force: bool) -> AddOptions {
        AddOptions {
            tool,
            cwd: None,
            config_dir: None,
            env: vec![],
            args: vec![],
            force,
        }
    }

    #[test]
    fn parse_env_pair_splits_on_the_first_equals() {
        assert_eq!(
            parse_env_pair("A=b=c").unwrap(),
            ("A".to_owned(), "b=c".to_owned())
        );
        assert!(parse_env_pair("nope").is_err());
        assert!(parse_env_pair("=x").is_err());
    }

    #[test]
    fn add_refuses_to_overwrite_without_force() {
        let tmp = tempfile::tempdir().unwrap();
        let paths = Paths::under(tmp.path());
        add(&paths, "home", options(ToolId::Gemini, false)).unwrap();
        assert!(add(&paths, "home", options(ToolId::Gemini, false)).is_err());
        assert!(add(&paths, "home", options(ToolId::Gemini, true)).is_ok());
    }

    #[test]
    fn add_refuses_secrets_and_writes_nothing() {
        let tmp = tempfile::tempdir().unwrap();
        let paths = Paths::under(tmp.path());
        let mut with_key = options(ToolId::Claude, false);
        with_key.env = vec![("ANTHROPIC_API_KEY".into(), "sk-ant".into())];
        assert!(add(&paths, "work", with_key).is_err());

        let mut with_token_arg = options(ToolId::Claude, false);
        with_token_arg.args = vec!["--token".into(), "abc".into()];
        assert!(add(&paths, "work", with_token_arg).is_err());

        assert!(!paths.config_file().exists(), "nothing should be written");
    }

    #[test]
    fn remove_a_profile() {
        let tmp = tempfile::tempdir().unwrap();
        let paths = Paths::under(tmp.path());
        add(&paths, "home", options(ToolId::Gemini, false)).unwrap();
        remove(&paths, "home").unwrap();
        assert!(remove(&paths, "home").is_err());
    }
}
