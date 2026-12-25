//! What in a directory may be read or changed.

use std::fs;
use std::path::{Component, Path, PathBuf};

use super::{Result, io, refuse};
use crate::adapters;
use crate::config::Config;
use crate::git::Git;
use crate::paths::{self, Paths, comparable};

/// Words that give away a file with a login, in a CLI's config directory.
const SECRET_WORDS: [&str; 4] = ["credential", "oauth", "token", "secret"];

/// Most files looked at before a directory is moved out of a CLI's.
const MAX_LOOK: usize = 10_000;

/// One CLI's config directory: the one in the home dir, a profile's, or the
/// one its own env var names.
#[derive(Debug, Clone)]
struct ToolDir {
    tool: &'static str,
    /// As [`comparable`] returns it.
    dir: PathBuf,
}

/// The directory the Files view shows. Paths are relative to it, with `/`.
#[derive(Debug, Clone)]
pub struct Root {
    dir: PathBuf,
    tools: Vec<ToolDir>,
    /// Profiles' directories that aren't full paths: which one is meant
    /// depends on where the CLI starts.
    relative: Vec<ToolDir>,
}

impl Root {
    pub fn open(dir: &Path, paths: &Paths, config: &Config) -> Result<Self> {
        let real = dir
            .canonicalize()
            .map(paths::strip_verbatim)
            .map_err(io(&dir.display().to_string()))?;
        if !real.is_dir() {
            return refuse(format!("{} isn't a folder", dir.display()));
        }
        let mut tools: Vec<ToolDir> = adapters::all()
            .iter()
            .map(|adapter| ToolDir {
                tool: adapter.display_name(),
                dir: comparable(&paths.home.join(adapter.config_dir_name())),
            })
            .collect();
        let mut relative = Vec::new();
        for profile in config.profiles.values() {
            for (tool, dir) in profile.tool_dirs() {
                let tool = adapters::get(tool).display_name();
                // A tab's program starts in the directory it shows.
                let from_here = comparable(&real.join(&dir));
                tools.push(ToolDir {
                    tool,
                    dir: from_here,
                });
                let names = dir.components();
                let names = names.filter(|part| matches!(part, Component::Normal(_)));
                let names = comparable_name(&names.collect::<PathBuf>());
                if dir.is_relative() && !names.as_os_str().is_empty() {
                    relative.push(ToolDir { tool, dir: names });
                }
            }
        }
        for (tool, dir) in &paths.tool_dirs {
            tools.push(ToolDir {
                tool: adapters::get(*tool).display_name(),
                dir: comparable(dir),
            });
        }
        Ok(Self {
            dir: real,
            tools,
            relative,
        })
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// The same rules for the whole repository the directory is in: paths then
    /// start at its top, as git's do.
    pub(super) fn repository(&self, git: &Git) -> Self {
        self.moved_to(git.root())
    }

    /// The same rules for another directory.
    pub(super) fn moved_to(&self, dir: &Path) -> Self {
        Self {
            dir: dir.to_owned(),
            tools: self.tools.clone(),
            relative: self.relative.clone(),
        }
    }

    /// Where `path` is on disk, whether it exists or not. Refuses what isn't
    /// inside the directory, also when a link on the way leads out of it.
    pub(super) fn resolve(&self, path: &str) -> Result<PathBuf> {
        let mut full = self.dir.clone();
        if !path.is_empty() {
            for part in path.split('/') {
                let plain = matches!(
                    Path::new(part).components().collect::<Vec<_>>()[..],
                    [Component::Normal(name)] if name == part
                );
                // On Windows `a:b` is a drive or a hidden stream of the file `a`.
                if !plain || (cfg!(windows) && part.contains([':', '\\'])) {
                    return refuse(format!("{path:?} isn't a path in this folder"));
                }
                full.push(part);
            }
        }
        let mut exists = full.as_path();
        while exists.symlink_metadata().is_err() {
            match exists.parent() {
                Some(parent) => exists = parent,
                None => break,
            }
        }
        let real = exists.canonicalize().map_err(io(path))?;
        if !comparable(&real).starts_with(comparable(&self.dir)) {
            return refuse(format!("{path} leads out of this folder"));
        }
        Ok(full)
    }

    /// Where to read `path` from.
    pub(super) fn readable(&self, path: &str) -> Result<PathBuf> {
        let full = self.resolve(path)?;
        if let Some(why) = self.closed(path) {
            return refuse(why);
        }
        Ok(full)
    }

    /// Why what's in `path` is never read, or `None`. Also for a file that is
    /// gone by now and only git still has.
    pub(super) fn closed(&self, path: &str) -> Option<String> {
        let tool = self.login_of(&self.dir.join(path))?;
        Some(format!(
            "{path} can hold {tool}'s login, and CLI Workspaces never reads those"
        ))
    }

    /// Where to write `path`, or make it.
    pub(super) fn writable(&self, path: &str) -> Result<PathBuf> {
        let full = self.readable(path)?;
        if let Some(why) = self.read_only(&full) {
            return refuse(why);
        }
        Ok(full)
    }

    /// Where `path` is, to rename or delete it with everything in it. Refuses
    /// a directory that a CLI's own is in.
    pub(super) fn movable(&self, path: &str) -> Result<PathBuf> {
        let full = self.writable(path)?;
        let real = resolved(&full);
        let own = |tool: &&ToolDir| tool.dir.starts_with(&real) && tool.dir.exists();
        if let Some(tool) = self.tools.iter().find(own) {
            return refuse(format!(
                "{path} has {}'s own folder in it, which can't be changed here",
                tool.tool
            ));
        }
        Ok(full)
    }

    /// Refuse to move something when a login in it is only recognized by the
    /// directory it's in now, such as `auth.json` in a copy of `.codex`.
    pub(super) fn keeps_logins_known(&self, from: &Path, to: &Path) -> Result<()> {
        let has = |path: &Path, dir: &str| {
            let mut parts = path.components();
            parts.any(|part| part.as_os_str().eq_ignore_ascii_case(dir))
        };
        let left = |dir: &str| has(from, dir) && !has(to, dir);
        if !from.is_dir() || !adapters::all().iter().any(|a| left(a.config_dir_name())) {
            return Ok(());
        }
        let mut open = vec![from.to_owned()];
        let mut seen = 0;
        while let Some(dir) = open.pop() {
            for item in fs::read_dir(&dir).map_err(io("the folder"))?.flatten() {
                seen += 1;
                let login = self.login_of(&item.path());
                if login.is_some() || seen > MAX_LOOK {
                    let tool = login.unwrap_or("a CLI");
                    return refuse(format!("{tool}'s login may be in there: move it yourself"));
                }
                if item.file_type().is_ok_and(|kind| kind.is_dir()) {
                    open.push(item.path());
                }
            }
        }
        Ok(())
    }

    /// Why nothing may be changed at `full`, or `None`.
    pub(super) fn read_only(&self, full: &Path) -> Option<String> {
        if let Some(tool) = self.tool_of(&resolved(full)) {
            return Some(format!(
                "this is {tool}'s own folder: files in it can be read here, not changed"
            ));
        }
        let git = full
            .strip_prefix(&self.dir)
            .unwrap_or(full)
            .components()
            .any(|part| part.as_os_str().eq_ignore_ascii_case(".git"));
        git.then(|| "git's own files can't be changed here".to_owned())
    }

    /// The CLI whose config directory `real` is in. `real` is [`resolved`].
    fn tool_of(&self, real: &Path) -> Option<&'static str> {
        self.in_tool(real).map(|(tool, _)| tool)
    }

    /// The same, and where in it `real` is.
    fn in_tool<'a>(&self, real: &'a Path) -> Option<(&'static str, &'a Path)> {
        self.tools.iter().find_map(|tool| {
            let rest = real.strip_prefix(&tool.dir).ok()?;
            Some((tool.tool, rest))
        })
    }

    /// The CLI whose login `full` is, or may be.
    pub(super) fn login_of(&self, full: &Path) -> Option<&'static str> {
        // Asked under both names when it's a link: the one it has and the one it leads to.
        [comparable_name(full), resolved(full)]
            .iter()
            .find_map(|path| self.login_at(path))
    }

    /// The same for a file that will be copied. `real` is where `full` leads to,
    /// which the caller knows already. It is stricter: a profile's directory
    /// that isn't a full path counts wherever it is in here, because its CLI
    /// may have been started in any directory.
    pub(super) fn login_to_copy(&self, full: &Path, real: &Path) -> Option<&'static str> {
        let real = paths::strip_verbatim(real.to_owned());
        [full, &real].iter().find_map(|path| {
            let path = comparable_name(path);
            let login = self.login_at(&path);
            login.or_else(|| self.with_relative_on(&path).login_at(&path))
        })
    }

    /// Only the directories in `relative`, where `path` goes through one.
    fn with_relative_on(&self, path: &Path) -> Self {
        let top = comparable_name(&self.dir);
        let on_path = |own: &ToolDir| {
            let inside = path.strip_prefix(&top).ok()?.ancestors().skip(1);
            let dir = inside.filter(|dir| dir.ends_with(&own.dir)).last()?;
            Some(ToolDir {
                tool: own.tool,
                dir: top.join(dir),
            })
        };
        Self {
            dir: self.dir.clone(),
            tools: self.relative.iter().filter_map(on_path).collect(),
            relative: Vec::new(),
        }
    }

    fn login_at(&self, path: &Path) -> Option<&'static str> {
        let name = path.file_name()?.to_string_lossy().to_lowercase();
        for adapter in adapters::all() {
            if !adapter
                .login_files()
                .iter()
                .any(|start| name.starts_with(start))
            {
                continue;
            }
            // `auth.json` is a login only in `.codex`; a name with a dot in
            // front is unmistakable anywhere, copies and backups included.
            let own_dir = path
                .components()
                .any(|part| part.as_os_str() == adapter.config_dir_name());
            if name.starts_with('.') || own_dir || self.tool_of(path).is_some() {
                return Some(adapter.display_name());
            }
        }
        // A login we don't know of, by its name or that of a directory it's in.
        let (tool, rest) = self.in_tool(path)?;
        let plain_text = Path::new(&name).extension().is_some_and(|ext| ext == "md");
        let gives_away = rest.components().any(|part| {
            let part = part.as_os_str().to_string_lossy().to_lowercase();
            part.starts_with(".env") || SECRET_WORDS.iter().any(|word| part.contains(word))
        });
        (gives_away && !plain_text).then_some(tool)
    }

    /// What a search leaves out, as git pathspecs: every CLI's config
    /// directory, or if this is one, the logins in it.
    pub(super) fn unsearched(&self) -> Vec<String> {
        let here = comparable(&self.dir);
        let inside = self.tool_of(&here).is_some();
        let mut specs: Vec<String> = self
            .tools
            .iter()
            .filter_map(|tool| tool.dir.strip_prefix(&here).ok())
            .filter(|rest| !rest.as_os_str().is_empty())
            .map(|rest| {
                let rest = rest.to_string_lossy().replace('\\', "/");
                format!(":(exclude,icase){}", escape_glob(&rest))
            })
            .collect();
        for adapter in adapters::all() {
            for start in adapter.login_files() {
                if inside || start.starts_with('.') {
                    specs.push(format!(":(exclude,icase,glob)**/{start}*"));
                } else {
                    let dir = adapter.config_dir_name();
                    specs.push(format!(":(exclude,icase,glob)**/{dir}/**/{start}*"));
                }
            }
        }
        if inside {
            for word in SECRET_WORDS {
                specs.push(format!(":(exclude,icase,glob)**/*{word}*"));
                specs.push(format!(":(exclude,icase,glob)**/*{word}*/**"));
            }
        }
        specs
    }
}

/// `*`, `?` and `[` in a pathspec, meant as themselves.
fn escape_glob(path: &str) -> String {
    let mut escaped = String::with_capacity(path.len());
    for c in path.chars() {
        if matches!(c, '*' | '?' | '[' | '\\') {
            escaped.push('\\');
        }
        escaped.push(c);
    }
    escaped
}

/// Where `full` really is, to compare; for something that doesn't exist yet,
/// by way of the directory it would be in.
fn resolved(full: &Path) -> PathBuf {
    if full.exists() {
        return comparable(full);
    }
    match (full.parent(), full.file_name()) {
        (Some(parent), Some(name)) => comparable_name(&resolved(parent).join(name)),
        _ => comparable_name(full),
    }
}

/// `path` as [`comparable`] writes it, without following links.
fn comparable_name(path: &Path) -> PathBuf {
    if cfg!(windows) {
        PathBuf::from(path.to_string_lossy().replace('/', "\\").to_lowercase())
    } else {
        path.to_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::super::testing::{Dir, link_dir};
    use super::super::{search, text};
    use super::*;
    use crate::adapters::ToolId;
    use crate::config::Profile;

    #[test]
    fn paths_that_leave_the_directory_are_refused() {
        let dir = Dir::new();
        std::fs::write(dir.temp.path().join("outside.txt"), "no").unwrap();
        dir.write("in/side.txt", "yes");
        let root = dir.root();
        assert!(root.readable("in/side.txt").is_ok());
        assert!(root.readable("").is_ok());
        assert!(root.writable("in/new.txt").is_ok(), "it needn't exist");
        for path in [
            "../outside.txt",
            "in/../../outside.txt",
            "in/..",
            ".",
            "in/./side.txt",
            "/etc/passwd",
            "in//side.txt",
            "in/",
        ] {
            assert!(root.readable(path).is_err(), "{path} can be read");
            assert!(root.writable(path).is_err(), "{path} can be written");
        }
        if cfg!(windows) {
            for path in ["C:", "C:/Windows", "in\\side.txt", "in/side.txt:hidden"] {
                assert!(root.readable(path).is_err(), "{path} can be read");
            }
        }
    }

    #[test]
    fn a_link_that_leads_out_is_refused() {
        let dir = Dir::new();
        let outside = dir.temp.path().join("outside");
        std::fs::create_dir(&outside).unwrap();
        std::fs::write(outside.join("secret.txt"), "no").unwrap();
        if !link_dir(&outside, &dir.path("link")) {
            eprintln!("can't make links here; skipping");
            return;
        }
        let root = dir.root();
        for path in ["link/secret.txt", "link/new.txt", "link"] {
            assert!(root.readable(path).is_err(), "{path} can be read");
            assert!(root.writable(path).is_err(), "{path} can be written");
        }
    }

    #[test]
    fn login_files_of_every_cli_are_refused_and_their_directories_are_read_only() {
        let dir = Dir::new();
        let home = &dir.paths.home;
        for file in [
            ".claude/.credentials.json",
            ".claude/settings.json",
            ".claude/backups/.claude.json.backup",
            ".claude/skills/tokens.md",
            ".claude.json",
            ".codex/auth.json",
            ".copilot/config.json",
            ".gemini/oauth_creds.json",
            ".gemini/some-token-store.json",
            "code/auth.json",
        ] {
            let path = home.join(file);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, "x").unwrap();
        }
        let root = Root::open(home, &dir.paths, &dir.config).unwrap();
        for login in [
            ".claude/.credentials.json",
            ".claude/backups/.claude.json.backup",
            ".claude.json",
            ".codex/auth.json",
            ".copilot/config.json",
            ".gemini/oauth_creds.json",
            ".gemini/some-token-store.json",
        ] {
            assert!(root.readable(login).is_err(), "{login} can be read");
        }
        if cfg!(windows) {
            assert!(root.readable(".CLAUDE/.Credentials.JSON").is_err());
        }
        for own in [".claude/settings.json", ".claude/skills/tokens.md"] {
            assert!(root.readable(own).is_ok(), "{own} can't be read");
            assert!(root.writable(own).is_err(), "{own} can be written");
        }
        assert!(root.writable(".claude/new.md").is_err());
        assert!(root.writable("code/auth.json").is_ok(), "the user's own");

        // The same when the config directory itself is what's shown.
        let root = Root::open(&home.join(".codex"), &dir.paths, &dir.config).unwrap();
        assert!(root.readable("auth.json").is_err());
        assert!(root.writable("notes.md").is_err());
    }

    #[test]
    fn a_profiles_config_directory_counts_too() {
        let mut dir = Dir::new();
        dir.write("codex-work/auth.json", "x");
        dir.write("codex-work/config.toml", "x");
        dir.config.profiles.insert(
            "work".to_owned(),
            Profile {
                tool: ToolId::Codex,
                cwd: None,
                config_dir: Some(dir.path("codex-work")),
                args: Vec::new(),
                env: Default::default(),
            },
        );
        let root = dir.root();
        assert!(root.readable("codex-work/auth.json").is_err());
        assert!(root.readable("codex-work/config.toml").is_ok());
        assert!(root.writable("codex-work/config.toml").is_err());
    }

    #[test]
    fn a_config_directory_a_profile_sets_with_env_counts_too() {
        let mut dir = Dir::new();
        dir.write("codex-work/auth.json", "sesame");
        dir.write("codex-work/config.toml", "x");
        // As `cliws profile add work --tool codex --env CODEX_HOME=...` saves it.
        let env = [("CODEX_HOME".to_owned(), dir.path("codex-work"))];
        dir.config.profiles.insert(
            "work".to_owned(),
            Profile {
                env: env
                    .map(|(key, value)| (key, value.to_string_lossy().into_owned()))
                    .into(),
                ..Profile::new(ToolId::Codex)
            },
        );
        let saved = toml::to_string(&dir.config).unwrap();
        std::fs::create_dir_all(&dir.paths.config_dir).unwrap();
        std::fs::write(dir.paths.config_file(), saved).unwrap();
        dir.config = Config::load(&dir.paths.config_file()).unwrap();

        let root = dir.root();
        let opened = text::read(&root, "codex-work/auth.json").map(|_| ());
        let why = opened.expect_err("the login was opened").to_string();
        assert!(why.contains("Codex CLI's login"), "{why}");
        let found = search::find(&root, "auth", None, false).unwrap();
        assert!(found.files.is_empty(), "the login was found by name");
        assert!(root.readable("codex-work/config.toml").is_ok());
        assert!(root.writable("codex-work/config.toml").is_err());
    }

    #[test]
    fn a_profiles_variable_counts_however_it_is_written() {
        let mut dir = Dir::new();
        dir.write("codex-work/auth.json", "x");
        dir.write("auth.json", "x");
        let full = dir.path("codex-work").to_string_lossy().into_owned();
        let mut open = |tool, key: &str, value: &str| {
            let mut profile = Profile::new(tool);
            profile.env.insert(key.to_owned(), value.to_owned());
            dir.config.profiles.insert("work".to_owned(), profile);
            dir.root()
        };
        for (tool, key, value) in [
            (ToolId::Codex, "codex_home", full.as_str()),
            (ToolId::Codex, "CODEX_HOME", "codex-work"),
            // A `codex` started from inside Claude Code gets it too.
            (ToolId::Claude, "CODEX_HOME", full.as_str()),
        ] {
            let root = open(tool, key, value);
            let login = root.readable("codex-work/auth.json");
            assert!(login.is_err(), "{tool} with {key}={value}");
            assert!(root.writable("auth.json").is_ok(), "the user's own");
        }
        // Spelled twice, either one may be what the tool gets.
        let mut twice = Profile::new(ToolId::Codex);
        for (key, value) in [("CODEX_HOME", "other"), ("codex_home", "codex-work")] {
            twice.env.insert(key.to_owned(), value.to_owned());
        }
        assert_eq!(twice.tool_dirs().len(), 2);

        let root = open(ToolId::Codex, "CODEX_HOME", "");
        assert!(root.writable("auth.json").is_ok(), "empty names nothing");
        let root = open(ToolId::Codex, "CODEX_HOME_OLD", &full);
        assert!(root.writable("codex-work/auth.json").is_ok());
    }

    #[test]
    fn a_profiles_other_home_directory_counts_by_the_config_directory_in_it() {
        let mut dir = Dir::new();
        dir.write("work/.gemini/.env", "x");
        dir.write("work/.gemini/settings.json", "x");
        dir.write("work/.env", "x");
        let full = dir.path("work").to_string_lossy().into_owned();
        for home in [full.as_str(), "work"] {
            let mut profile = Profile::new(ToolId::Gemini);
            profile
                .env
                .insert("GEMINI_CLI_HOME".to_owned(), home.to_owned());
            dir.config.profiles.insert("work".to_owned(), profile);
            let root = dir.root();
            assert!(root.readable("work/.gemini/.env").is_err(), "{home}");
            let settings = "work/.gemini/settings.json";
            assert!(root.readable(settings).is_ok(), "{home}");
            assert!(root.writable(settings).is_err(), "{home}");
            assert!(root.writable("work/.env").is_ok(), "the user's own");
        }
    }

    #[test]
    fn a_profiles_copilot_home_is_itself_the_config_directory() {
        let mut dir = Dir::new();
        for file in ["config.json", "session-store.db", "settings.json"] {
            dir.write(&format!("copilot-work/{file}"), "x");
        }
        dir.write("config.json", "x");
        let mut profile = Profile::new(ToolId::Copilot);
        let env = ("COPILOT_HOME".to_owned(), "copilot-work".to_owned());
        profile.env.extend([env]);
        dir.config.profiles.insert("work".to_owned(), profile);
        let root = dir.root();
        for refused in ["copilot-work/config.json", "copilot-work/session-store.db"] {
            assert!(root.readable(refused).is_err(), "{refused}");
        }
        assert!(root.readable("copilot-work/settings.json").is_ok());
        assert!(root.writable("copilot-work/settings.json").is_err());
        assert!(root.writable("config.json").is_ok(), "the user's own");
    }

    #[test]
    fn a_config_directory_from_the_tools_own_variable_counts_too() {
        let mut dir = Dir::new();
        dir.write("codex/auth.json", "x");
        dir.write("codex/config.toml", "x");
        let own = (ToolId::Codex, dir.path("codex"));
        dir.paths.tool_dirs.push(own);
        let root = dir.root();
        assert!(root.readable("codex/auth.json").is_err());
        assert!(root.readable("codex/config.toml").is_ok());
        assert!(root.writable("codex/config.toml").is_err());
    }

    #[test]
    fn a_login_is_recognized_by_its_directory_too() {
        let dir = Dir::new();
        dir.in_home(&[
            ".gemini/mcp-oauth-tokens/server.json",
            ".gemini/.env",
            ".gemini/commands/plan.toml",
            "code/.env",
            "code/tokens/list.json",
        ]);
        let root = dir.home();
        for login in [".gemini/mcp-oauth-tokens/server.json", ".gemini/.env"] {
            assert!(root.readable(login).is_err(), "{login} can be read");
        }
        for own in [
            ".gemini/commands/plan.toml",
            "code/.env",
            "code/tokens/list.json",
        ] {
            assert!(root.readable(own).is_ok(), "{own} can't be read");
        }
    }

    #[test]
    fn a_projects_own_claude_directory_can_be_changed_but_not_gits() {
        let dir = Dir::new();
        dir.write(".claude/settings.json", "{}");
        dir.write(".git/config", "");
        dir.write(".gitignore", "");
        let root = dir.root();
        assert!(root.writable(".claude/settings.json").is_ok());
        assert!(root.writable(".gitignore").is_ok());
        assert!(root.readable(".git/config").is_ok());
        assert!(root.writable(".git/config").is_err());
        assert!(root.writable(".git/hooks/pre-commit").is_err());
    }
}
