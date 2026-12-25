//! Our own config file (`config.toml`): profiles, workspaces, folders and settings.
//!
//! Reads go through serde. Writes go through `toml_edit`, so comments and
//! formatting the user added by hand survive.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use toml_edit::{DocumentMut, Item, Table, TableLike};

use crate::adapters::{self, ToolId};
use crate::color::{self, Rgb};
use crate::icon;
use crate::launcher::Launch;
use crate::layout::Layout;

#[derive(Debug, Default, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    #[serde(default)]
    pub profiles: BTreeMap<String, Profile>,
    #[serde(default)]
    pub workspaces: BTreeMap<String, Workspace>,
    /// Folders that group workspaces in the sidebar, keyed by path (`work/clients`).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub folders: BTreeMap<String, Folder>,
    #[serde(default, skip_serializing_if = "TuiSettings::is_default")]
    pub tui: TuiSettings,
    #[serde(default, skip_serializing_if = "Appearance::is_default")]
    pub appearance: Appearance,
}

/// A folder that groups workspaces, such as `work` or `work/clients`. Folders
/// exist only in this config, like bookmark folders: they have nothing to do
/// with folders on disk, and a workspace in `work` can point anywhere.
#[derive(Debug, Default, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Folder {
    /// A color name or `#RRGGBB`. Without one, the folder takes its parent's
    /// color, and at the top `[appearance] folder_color`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
}

/// The `[appearance]` section.
#[derive(Debug, Default, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Appearance {
    /// Color of folders that don't set one (and whose parents don't either).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub folder_color: Option<String>,
    /// Desktop window: what shows through its background. Default: nothing.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub backdrop: Option<Backdrop>,
    /// Desktop window: how opaque the background is over the backdrop, in
    /// percent (`MIN_OPACITY`-100). Default `DEFAULT_OPACITY`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub opacity: Option<u8>,
}

/// What the desktop window shows through its background.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Backdrop {
    /// A solid background.
    #[default]
    None,
    /// Windows 11 Mica: the desktop wallpaper, blurred and tinted.
    Mica,
    /// Acrylic: whatever is behind the window, blurred.
    Acrylic,
}

/// Lowest `[appearance] opacity`: below it text gets hard to read.
pub const MIN_OPACITY: u8 = 20;
/// `[appearance] opacity` when it isn't set.
pub const DEFAULT_OPACITY: u8 = 80;

impl Appearance {
    fn is_default(&self) -> bool {
        self == &Self::default()
    }

    pub fn backdrop(&self) -> Backdrop {
        self.backdrop.unwrap_or_default()
    }

    /// The background opacity to use, in percent: 100 without a backdrop.
    pub fn opacity(&self) -> u8 {
        match self.backdrop() {
            Backdrop::None => 100,
            _ => self.opacity.unwrap_or(DEFAULT_OPACITY),
        }
    }

    pub fn folder_rgb(&self) -> Option<Rgb> {
        self.folder_color
            .as_deref()
            .and_then(|text| color::parse(text).ok())
    }

    pub fn validate(&self) -> Result<(), ConfigError> {
        if let Some(text) = &self.folder_color {
            color::parse(text)
                .map_err(|err| ConfigError::BadAppearance(format!("folder_color: {err}")))?;
        }
        if let Some(opacity) = self.opacity
            && !(MIN_OPACITY..=100).contains(&opacity)
        {
            return Err(ConfigError::BadAppearance(format!(
                "opacity {opacity} must be {MIN_OPACITY}-100 (percent)"
            )));
        }
        Ok(())
    }
}

/// The `[tui]` section.
#[derive(Debug, Default, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TuiSettings {
    /// The key that starts a cliws command in the TUI, such as `ctrl+]`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prefix: Option<String>,
    /// The shell for shell tabs and `cliws ws open --here`, such as `pwsh`.
    /// Default: `%COMSPEC%` on Windows, `$SHELL` elsewhere.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shell: Option<String>,
}

impl TuiSettings {
    fn is_default(&self) -> bool {
        self == &Self::default()
    }
}

/// A saved folder you work in. Several workspaces may share one folder.
/// Opening a workspace starts a plain shell there, unless the user saved a
/// layout for it by hand: then the desktop window opens one tab split into
/// panes, each starting the program saved for it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Workspace {
    pub dir: PathBuf,
    /// The folder it's in, such as `work/clients`; `None`: the top level.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub folder: Option<String>,
    /// A built-in icon name (see `icon::BUILT_IN`), drawn in the workspace's
    /// color, or short custom text such as `AP` or an emoji.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
    /// A color name (see `color::NAMED`) or `#RRGGBB`. Colors the icon, the
    /// name and the terminal tab.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    /// How the desktop window splits this workspace's tab. `None`: one plain shell.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layout: Option<Layout>,
    /// What each pane runs, left to right then top to bottom, written as
    /// `"shell"`, `"claude"`, `"claude:work"` or `"run:dev"`. Empty: every pane is
    /// a shell. A profile or command named here may be missing; only starting
    /// that pane fails.
    #[serde(default, skip_serializing_if = "Vec::is_empty", with = "pane_labels")]
    pub panes: Vec<Launch>,
    /// Command lines the user saved to start here, by name: `dev = "npm run dev"`.
    /// An older cliws can't read a config with one in it, so none are written
    /// until the user saves one. Last, because it's a table in the file.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub commands: BTreeMap<String, String>,
}

/// Panes as label strings in config.toml (`"claude:work"`), while `Launch`
/// itself stays a tagged object in JSON for the desktop window.
mod pane_labels {
    use serde::{Deserialize, Deserializer, Serializer, de};

    use crate::launcher::Launch;

    pub fn serialize<S: Serializer>(panes: &[Launch], serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_seq(panes.iter().map(Launch::label))
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(
        deserializer: D,
    ) -> Result<Vec<Launch>, D::Error> {
        Vec::<String>::deserialize(deserializer)?
            .iter()
            .map(|label| label.parse().map_err(de::Error::custom))
            .collect()
    }
}

/// Longest icon allowed, in chars. Enough for emoji with modifiers.
pub const MAX_ICON_CHARS: usize = 8;

/// How to start one tool. Profiles keep separate, legitimate accounts or
/// setups apart (for example work vs personal). The user always picks one by hand.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Profile {
    pub tool: ToolId,
    /// Directory to start the tool in.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cwd: Option<PathBuf>,
    /// Separate config dir for the tool, via its official override env var.
    /// The tool's own login flow runs inside it the first time.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub config_dir: Option<PathBuf>,
    /// Extra args, put before any args given on the command line.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub args: Vec<String>,
    /// Plain, non-secret env vars for the tool. Anything that looks like a
    /// key, token or password is refused: CLI Workspaces never stores secrets.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub env: BTreeMap<String, String>,
}

const NAME_RULE: &str = "use 1-64 letters, digits, '-' and '_'";
const LOOKS_SECRET: &str = "looks like a key, token or password. CLI Workspaces never stores \
    secrets; log in through the tool itself, or set it in your own environment";

#[derive(Debug, thiserror::Error, PartialEq)]
pub enum ConfigError {
    #[error("{kind} name {name:?} is invalid: {}", NAME_RULE)]
    BadName { kind: &'static str, name: String },
    #[error("workspace {workspace:?}: {reason}")]
    BadWorkspace { workspace: String, reason: String },
    /// `place` says where it was found, such as `profile "work"`.
    #[error("{place}: {what} {}", LOOKS_SECRET)]
    LooksSecret { place: String, what: String },
    #[error(
        "profile {profile:?}: a config folder of its own isn't known to give {tool} its own login, \
         so `config_dir` can't be used"
    )]
    NoConfigDirOverride { profile: String, tool: ToolId },
    #[error("[tui] {0}")]
    BadTuiSetting(String),
    #[error("folder {folder:?}: {reason}")]
    BadFolder { folder: String, reason: String },
    #[error("[appearance] {0}")]
    BadAppearance(String),
}

/// Longest folder name (one level of a folder path), in chars.
pub const MAX_FOLDER_CHARS: usize = 40;
/// Deepest folder nesting.
pub const MAX_FOLDER_DEPTH: usize = 8;

/// A folder path as typed (`work/clients`, ` work\clients/ `) in its saved
/// form: levels separated by `/`, each trimmed, no empty levels.
pub fn normalize_folder_path(text: &str) -> Result<String, ConfigError> {
    let path = text
        .split(['/', '\\'])
        .map(str::trim)
        .filter(|level| !level.is_empty())
        .collect::<Vec<_>>()
        .join("/");
    validate_folder_path(&path)?;
    Ok(path)
}

/// Check a folder path in its saved form (see [`normalize_folder_path`]).
pub fn validate_folder_path(path: &str) -> Result<(), ConfigError> {
    let bad = |reason: String| ConfigError::BadFolder {
        folder: path.to_owned(),
        reason,
    };
    if path.is_empty() {
        return Err(bad("a folder needs a name".to_owned()));
    }
    let levels: Vec<&str> = path.split('/').collect();
    if levels.len() > MAX_FOLDER_DEPTH {
        return Err(bad(format!(
            "folders can be nested at most {MAX_FOLDER_DEPTH} deep"
        )));
    }
    for level in levels {
        if level.is_empty() || level.trim() != level {
            return Err(bad(
                "use names separated by '/', like work/clients, without spaces around them"
                    .to_owned(),
            ));
        }
        if level == "." || level == ".." {
            return Err(bad(format!("{level:?} can't be a folder name")));
        }
        if level.chars().count() > MAX_FOLDER_CHARS {
            return Err(bad(format!(
                "{level:?} is too long: at most {MAX_FOLDER_CHARS} characters per name"
            )));
        }
        if level.chars().any(|c| c.is_control() || c == '\\') {
            return Err(bad(
                "names can't contain control characters or '\\'".to_owned()
            ));
        }
    }
    Ok(())
}

/// The last level of a folder path: `clients` for `work/clients`.
pub fn folder_name(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

/// The folder a folder is in: `work` for `work/clients`, `None` at the top.
pub fn folder_parent(path: &str) -> Option<&str> {
    path.rsplit_once('/').map(|(parent, _)| parent)
}

/// `path` and every folder above it, outermost first: `work`, `work/clients`.
pub fn folder_and_ancestors(path: &str) -> Vec<&str> {
    path.match_indices('/')
        .map(|(i, _)| &path[..i])
        .chain(std::iter::once(path))
        .collect()
}

/// Whether `path` is `folder` or inside it.
pub fn folder_contains(folder: &str, path: &str) -> bool {
    path == folder
        || path
            .strip_prefix(folder)
            .is_some_and(|rest| rest.starts_with('/'))
}

fn validate_name(kind: &'static str, name: &str) -> Result<(), ConfigError> {
    let ok = !name.is_empty()
        && name.len() <= 64
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
    if ok {
        Ok(())
    } else {
        Err(ConfigError::BadName {
            kind,
            name: name.to_owned(),
        })
    }
}

pub fn validate_profile_name(name: &str) -> Result<(), ConfigError> {
    validate_name("profile", name)
}

pub fn validate_workspace_name(name: &str) -> Result<(), ConfigError> {
    validate_name("workspace", name)
}

pub fn validate_command_name(name: &str) -> Result<(), ConfigError> {
    validate_name("command", name)
}

impl Workspace {
    pub fn new(dir: PathBuf) -> Self {
        Self {
            dir,
            folder: None,
            icon: None,
            color: None,
            layout: None,
            panes: Vec::new(),
            commands: BTreeMap::new(),
        }
    }

    /// The saved layout, or one pane when there is none.
    pub fn layout(&self) -> Layout {
        self.layout.unwrap_or_default()
    }

    /// Whether the user saved a layout or panes for this workspace.
    pub fn has_layout(&self) -> bool {
        self.layout.is_some() || !self.panes.is_empty()
    }

    /// What each pane of `layout()` runs: exactly one entry per pane, shells
    /// where nothing is saved.
    pub fn pane_launches(&self) -> Vec<Launch> {
        self.panes
            .iter()
            .cloned()
            .chain(std::iter::repeat(Launch::Shell))
            .take(self.layout().pane_count())
            .collect()
    }

    /// Whether one of the panes starts `profile`.
    pub fn uses_profile(&self, profile: &str) -> bool {
        self.panes
            .iter()
            .any(|pane| matches!(pane, Launch::Tool { profile: Some(name), .. } if name == profile))
    }

    /// The panes that run the saved command `command`, counted from 1.
    pub fn panes_running(&self, command: &str) -> Vec<usize> {
        let runs = |pane: &Launch| matches!(pane, Launch::Command { name } if name == command);
        (1..)
            .zip(&self.panes)
            .filter(|(_, pane)| runs(pane))
            .map(|(number, _)| number)
            .collect()
    }

    /// The icon's symbol, with built-in names resolved.
    pub fn symbol(&self) -> Option<&str> {
        self.icon.as_deref().map(icon::resolve)
    }

    /// The workspace's color, if it has a valid one.
    pub fn rgb(&self) -> Option<Rgb> {
        self.color
            .as_deref()
            .and_then(|text| color::parse(text).ok())
    }

    /// The name as shown to people: icon first, if there is one.
    pub fn label(&self, name: &str) -> String {
        match self.symbol() {
            Some(symbol) => format!("{symbol} {name}"),
            None => name.to_owned(),
        }
    }

    pub fn validate(&self, name: &str) -> Result<(), ConfigError> {
        validate_workspace_name(name)?;
        let bad = |reason: String| ConfigError::BadWorkspace {
            workspace: name.to_owned(),
            reason,
        };
        if !self.dir.is_absolute() {
            return Err(bad(format!(
                "dir {} must be an absolute path",
                self.dir.display()
            )));
        }
        if let Some(folder) = &self.folder {
            validate_folder_path(folder).map_err(|err| bad(err.to_string()))?;
        }
        if let Some(icon) = &self.icon {
            let count = icon::resolve(icon).chars().count();
            if count == 0 || count > MAX_ICON_CHARS {
                return Err(bad(format!(
                    "icon must be a built-in name or 1-{MAX_ICON_CHARS} characters; \
                     built-ins: {}",
                    icon::names()
                )));
            }
            // ';' separates commands in Windows Terminal's `wt` command line.
            if icon.chars().any(|c| c.is_control() || c == ';' || c == '"') {
                return Err(bad(
                    "icon can't contain control characters, ';' or '\"'".to_owned()
                ));
            }
        }
        if let Some(text) = &self.color {
            color::parse(text).map_err(bad)?;
        }
        // Before the panes, since what is said about those shows the name of a command.
        for (command, line) in &self.commands {
            validate_command(command, line, name)?;
        }
        let layout = self.layout();
        if !self.panes.is_empty() && self.panes.len() != layout.pane_count() {
            return Err(bad(pane_count_mismatch(layout, self.panes.len())));
        }
        for pane in &self.panes {
            match pane {
                Launch::Tool {
                    profile: Some(profile),
                    ..
                } => validate_profile_name(profile).map_err(|err| bad(err.to_string()))?,
                Launch::Command { name } => {
                    validate_command_name(name).map_err(|err| bad(err.to_string()))?
                }
                _ => {}
            }
        }
        Ok(())
    }
}

/// Why a saved command's name or line is refused.
enum Refused<'a> {
    /// The part that looks like a secret. Never show more of it than `redact` does.
    Secret(&'a str),
    /// What else is wrong, to go on after "this command ".
    Rule(String),
}

/// By the same rules as a profile: never a secret, here either (`API_KEY = "..."` would be one).
fn refused_name(name: &str) -> Option<Refused<'_>> {
    let secret = secret_in_line(name).or(looks_like_secret_name(name).then_some(name));
    let invalid = || validate_command_name(name).is_err();
    secret
        .map(Refused::Secret)
        .or_else(|| invalid().then(|| Refused::Rule(format!("is invalid: {NAME_RULE}"))))
}

fn refused_line(line: &str) -> Option<Refused<'_>> {
    if let Some(found) = secret_in_line(line) {
        return Some(Refused::Secret(found));
    }
    let reason = if line.trim().is_empty() {
        "is empty".to_owned()
    } else if line.chars().any(char::is_control) {
        "must be one line, without control characters".to_owned()
    } else {
        let tool = tool_started_by(line)?;
        format!(
            "starts {tool}, which isn't a command to save: pick it in the menu, and keep its \
             options in a profile (cliws profile add <name> --tool {tool} --arg ...)"
        )
    };
    Some(Refused::Rule(reason))
}

/// Check one saved command of `workspace`.
fn validate_command(name: &str, line: &str, workspace: &str) -> Result<(), ConfigError> {
    let secret = |place: String, found: &str| ConfigError::LooksSecret {
        place,
        what: format!("{:?}", redact(found)),
    };
    // Before the line, since what is said about that shows the name.
    match refused_name(name) {
        Some(Refused::Secret(found)) => {
            let place = format!("workspace {workspace:?}, a command's name");
            return Err(secret(place, found));
        }
        Some(Refused::Rule(_)) => return validate_command_name(name),
        None => {}
    }
    match refused_line(line) {
        Some(Refused::Secret(found)) => {
            let place = format!("workspace {workspace:?}, command {name:?}");
            Err(secret(place, found))
        }
        Some(Refused::Rule(reason)) => Err(ConfigError::BadWorkspace {
            workspace: workspace.to_owned(),
            reason: format!("command {name:?} {reason}"),
        }),
        None => Ok(()),
    }
}

/// What is wrong with a command someone is typing, for a form that says it next to each field.
#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize)]
pub struct CommandProblems {
    pub name: Option<String>,
    pub line: Option<String>,
}

/// Check the commands of one workspace, as (name, command line), before they are saved.
/// One answer for each, in their order.
pub fn check_commands(commands: &[(String, String)]) -> Vec<CommandProblems> {
    let said = |part: &str, refused: Refused| match refused {
        Refused::Secret(found) => format!("{:?} {LOOKS_SECRET}", redact(found)),
        Refused::Rule(reason) => format!("This {part} {reason}"),
    };
    let mut names = BTreeSet::new();
    let check = |(name, line): &(String, String)| {
        let (name, line) = (name.trim(), line.trim());
        // Saving both would keep only the line of the later one.
        let twice = !names.insert(name.to_owned());
        CommandProblems {
            name: refused_name(name)
                .map(|refused| said("name", refused))
                .or_else(|| twice.then(|| "Another command has this name".to_owned())),
            line: refused_line(line).map(|refused| said("command", refused)),
        }
    };
    commands.iter().map(check).collect()
}

/// The CLI a command line starts, going by its first word. It points people to
/// profiles; it isn't a lock.
fn tool_started_by(line: &str) -> Option<ToolId> {
    // PowerShell's `& "C:\...\claude.exe"`, cmd's `(claude)` and `@claude`.
    let line = line.trim_start_matches(|c: char| c.is_whitespace() || "&(@".contains(c));
    let word = match line.chars().next()? {
        quote @ ('"' | '\'') => line[1..].split(quote).next()?,
        _ => line
            .split(|c: char| c.is_whitespace() || "&|;,<>()=".contains(c))
            .next()?,
    };
    let file = word.rsplit(['/', '\\']).next()?.to_ascii_lowercase();
    let program = [".exe", ".cmd", ".bat", ".ps1"]
        .iter()
        .find_map(|ext| file.strip_suffix(ext))
        .unwrap_or(&file);
    adapters::all()
        .iter()
        .find(|adapter| adapter.binary_name() == program)
        .map(|adapter| adapter.id())
}

/// "the grid layout has 4 panes, but 3 were given ..."
pub fn pane_count_mismatch(layout: Layout, given: usize) -> String {
    let count = layout.pane_count();
    let plural = if count == 1 { "" } else { "s" };
    let were = if given == 1 { "was" } else { "were" };
    format!(
        "the {layout} layout ({}) has {count} pane{plural}, but {given} {were} given; \
         give one per pane, left to right then top to bottom",
        layout.name()
    )
}

impl Profile {
    pub fn new(tool: ToolId) -> Self {
        Self {
            tool,
            cwd: None,
            config_dir: None,
            args: Vec::new(),
            env: BTreeMap::new(),
        }
    }

    /// The config dirs this profile gives the tools, each with the tool that
    /// uses it: `config_dir`, and any set in `env` through a tool's own
    /// variable. As written, so one may be relative to where the tool starts.
    pub fn tool_dirs(&self) -> Vec<(ToolId, PathBuf)> {
        let own = self.config_dir.iter().map(|dir| (self.tool, dir.clone()));
        let set = self.env.iter().filter(|(_, dir)| !dir.is_empty());
        let set = set.filter_map(|(key, dir)| {
            adapters::all().into_iter().find_map(|adapter| {
                let dir = adapter.config_dir_from(key, Path::new(dir))?;
                Some((adapter.id(), dir))
            })
        });
        own.chain(set).collect()
    }

    /// The one of [`Profile::tool_dirs`] that its own tool uses: `config_dir`
    /// is set last, so it wins over `env`. `None`: the same as without a profile.
    pub fn own_tool_dir(&self) -> Option<PathBuf> {
        let from_env = || {
            let mut dirs = self.tool_dirs().into_iter().rev();
            dirs.find(|(tool, _)| *tool == self.tool)
                .map(|(_, dir)| dir)
        };
        self.config_dir.clone().or_else(from_env)
    }

    /// Enforce the account-safety rules from CLAUDE.md on one profile.
    pub fn validate(&self, name: &str) -> Result<(), ConfigError> {
        validate_profile_name(name)?;
        let adapter = adapters::get(self.tool);
        let secret = |what: String| ConfigError::LooksSecret {
            place: format!("profile {name:?}"),
            what,
        };
        for (key, value) in &self.env {
            if looks_like_secret_name(key) {
                return Err(secret(format!("env var {key}")));
            }
            if looks_like_token(value) {
                return Err(secret(format!("the value of env var {key}")));
            }
        }
        for arg in &self.args {
            if looks_like_secret_arg(arg) {
                return Err(secret(format!("argument {:?}", redact(arg))));
            }
        }
        if self.config_dir.is_some() && !adapter.config_dir_has_login() {
            return Err(ConfigError::NoConfigDirOverride {
                profile: name.to_owned(),
                tool: self.tool,
            });
        }
        Ok(())
    }
}

/// Env var or flag names that usually hold secrets.
pub fn looks_like_secret_name(name: &str) -> bool {
    let upper = name.to_ascii_uppercase().replace('-', "_");
    let official = adapters::all()
        .iter()
        .any(|adapter| adapter.api_key_vars().iter().any(|var| *var == upper));
    official
        || [
            "TOKEN",
            "SECRET",
            "PASSWORD",
            "PASSWD",
            "CREDENTIAL",
            "AUTH",
            "COOKIE",
            "API_KEY",
            "APIKEY",
            "PRIVATE_KEY",
        ]
        .iter()
        .any(|word| upper.contains(word))
        || upper.ends_with("_KEY")
        || upper == "KEY"
}

/// Values that look like a real key or token from a well-known provider.
pub fn looks_like_token(value: &str) -> bool {
    const PREFIXES: &[&str] = &[
        "sk-",
        "sk_",
        "ghp_",
        "gho_",
        "ghu_",
        "ghs_",
        "ghr_",
        "github_pat_",
        "glpat-",
        "AIza",
        "xoxb-",
        "xoxp-",
        "xoxa-",
        "ya29.",
    ];
    let value = value.trim();
    value.len() >= 12 && PREFIXES.iter().any(|prefix| value.starts_with(prefix))
}

/// An argument that is a token, or an option that takes one, such as `--api-key`.
fn looks_like_secret_arg(arg: &str) -> bool {
    let flag = arg.trim_start_matches('-').split('=').next().unwrap_or("");
    (arg.starts_with('-') && looks_like_secret_name(flag)) || looks_like_token(arg)
}

/// The part of a command line that a profile would refuse as an argument or a
/// variable: `--api-key`, `API_KEY=x`, or a token anywhere in it. Naming a
/// variable (`%API_KEY%`) is fine: its value stays in the user's environment.
fn secret_in_line(line: &str) -> Option<&str> {
    let is_name = |c: char| c.is_ascii_alphanumeric() || c == '_' || c == '-';
    let words = line.split(|c: char| c.is_whitespace() || "\"'`;&|()<>".contains(c));
    let values = line.split(|c: char| !is_name(c) && c != '.');
    let mut assigned = line.match_indices('=').filter_map(|(at, _)| {
        let before = line[..at].trim_end();
        before.rsplit(|c: char| !is_name(c)).next()
    });
    words
        .chain(values)
        .find(|word| looks_like_secret_arg(word))
        .or_else(|| assigned.find(|name| looks_like_secret_name(name)))
}

/// First few characters only, for error messages.
pub(crate) fn redact(text: &str) -> String {
    let shown: String = text.chars().take(4).collect();
    if text.chars().count() > 4 {
        format!("{shown}...")
    } else {
        shown
    }
}

impl Config {
    pub fn validate(&self) -> Result<(), ConfigError> {
        self.profiles
            .iter()
            .try_for_each(|(name, profile)| profile.validate(name))?;
        self.workspaces
            .iter()
            .try_for_each(|(name, workspace)| workspace.validate(name))?;
        for (path, folder) in &self.folders {
            validate_folder_path(path)?;
            if let Some(text) = &folder.color {
                color::parse(text).map_err(|reason| ConfigError::BadFolder {
                    folder: path.clone(),
                    reason,
                })?;
            }
        }
        self.appearance.validate()?;
        if let Some(prefix) = &self.tui.prefix {
            crate::tui::keys::Prefix::parse(prefix).map_err(ConfigError::BadTuiSetting)?;
        }
        if let Some(shell) = &self.tui.shell
            && (shell.trim().is_empty() || shell.chars().any(char::is_control))
        {
            return Err(ConfigError::BadTuiSetting(format!(
                "shell {shell:?} must be a program name or path"
            )));
        }
        Ok(())
    }

    /// Load `path`. A missing file is an empty config.
    pub fn load(path: &Path) -> Result<Self> {
        let text = match fs::read_to_string(path) {
            Ok(text) => text,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(Self::default()),
            Err(err) => return Err(err).with_context(|| format!("reading {}", path.display())),
        };
        let config: Self =
            toml::from_str(&text).with_context(|| format!("parsing {}", path.display()))?;
        config.validate()?;
        Ok(config)
    }

    pub fn profile(&self, name: &str) -> Result<&Profile> {
        self.profiles
            .get(name)
            .with_context(|| format!("no profile named {name:?}; see `cliws profile list`"))
    }

    pub fn workspace(&self, name: &str) -> Result<&Workspace> {
        self.workspaces
            .get(name)
            .with_context(|| format!("no workspace named {name:?}; see `cliws ws list`"))
    }

    /// The command line saved as `name` in a workspace.
    pub fn command(&self, workspace: &str, name: &str) -> Result<&str> {
        self.workspace(workspace)?
            .commands
            .get(name)
            .map(String::as_str)
            .with_context(|| {
                format!(
                    "workspace {workspace:?} has no command {name:?}; \
                     see `cliws ws show {workspace}`"
                )
            })
    }

    /// Every folder: the ones in `[folders]`, the ones workspaces are in, and
    /// all folders above those. Sorted, so parents come before their children.
    pub fn folder_paths(&self) -> BTreeSet<String> {
        let named = self.folders.keys().map(String::as_str);
        let used = self
            .workspaces
            .values()
            .filter_map(|ws| ws.folder.as_deref());
        named
            .chain(used)
            .flat_map(folder_and_ancestors)
            .map(str::to_owned)
            .collect()
    }

    /// Whether the folder exists (see [`Config::folder_paths`]).
    pub fn has_folder(&self, path: &str) -> bool {
        self.folders
            .keys()
            .any(|known| folder_contains(path, known))
            || self
                .workspaces
                .values()
                .filter_map(|ws| ws.folder.as_deref())
                .any(|folder| folder_contains(path, folder))
    }

    /// A folder's color: its own, else the nearest parent's, else
    /// `[appearance] folder_color`.
    pub fn folder_rgb(&self, path: &str) -> Option<Rgb> {
        folder_and_ancestors(path)
            .into_iter()
            .rev()
            .filter_map(|folder| self.folders.get(folder)?.color.as_deref())
            .find_map(|text| color::parse(text).ok())
            .or_else(|| self.appearance.folder_rgb())
    }

    /// Names of the workspaces with a pane that starts `profile`.
    pub fn workspaces_using_profile(&self, profile: &str) -> Vec<&str> {
        self.workspaces
            .iter()
            .filter(|(_, ws)| ws.uses_profile(profile))
            .map(|(name, _)| name.as_str())
            .collect()
    }
}

const PROFILES: &str = "profiles";
const WORKSPACES: &str = "workspaces";
const FOLDERS: &str = "folders";
const APPEARANCE: &str = "appearance";

/// Edits `config.toml` in place, keeping comments and layout.
pub struct ConfigFile {
    path: PathBuf,
    doc: DocumentMut,
}

impl ConfigFile {
    pub fn open(path: &Path) -> Result<Self> {
        let text = match fs::read_to_string(path) {
            Ok(text) => text,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => String::new(),
            Err(err) => return Err(err).with_context(|| format!("reading {}", path.display())),
        };
        let doc = text
            .parse::<DocumentMut>()
            .with_context(|| format!("parsing {}", path.display()))?;
        Ok(Self {
            path: path.to_path_buf(),
            doc,
        })
    }

    /// Add or replace a profile.
    pub fn set_profile(&mut self, name: &str, profile: &Profile) -> Result<()> {
        profile.validate(name)?;
        self.set_entry(PROFILES, name, profile)
    }

    /// Remove a profile. Returns whether it existed.
    pub fn remove_profile(&mut self, name: &str) -> bool {
        self.section(PROFILES).remove(name).is_some()
    }

    /// Add or replace a workspace.
    pub fn set_workspace(&mut self, name: &str, workspace: &Workspace) -> Result<()> {
        workspace.validate(name)?;
        self.set_entry(WORKSPACES, name, workspace)
    }

    /// Remove a workspace. Returns whether it existed.
    pub fn remove_workspace(&mut self, name: &str) -> bool {
        self.section(WORKSPACES).remove(name).is_some()
    }

    /// Rename a workspace, keeping its settings and any comments inside it.
    pub fn rename_workspace(&mut self, old: &str, new: &str) -> Result<()> {
        validate_workspace_name(new)?;
        let section = self.section(WORKSPACES);
        anyhow::ensure!(
            !section.contains_key(new),
            "a workspace named {new:?} already exists"
        );
        let item = section
            .remove(old)
            .with_context(|| format!("no workspace named {old:?}"))?;
        section.insert(new, item);
        Ok(())
    }

    /// Add or replace a folder's settings. Its parents need no entry.
    pub fn set_folder(&mut self, path: &str, folder: &Folder) -> Result<()> {
        validate_folder_path(path)?;
        if let Some(text) = &folder.color {
            color::parse(text).map_err(|reason| ConfigError::BadFolder {
                folder: path.to_owned(),
                reason,
            })?;
        }
        self.set_entry(FOLDERS, path, folder)
    }

    /// Give `path` and every folder above it an entry, so they stay when they
    /// become empty. Existing entries are left as they are.
    pub fn ensure_folder(&mut self, path: &str) -> Result<()> {
        validate_folder_path(path)?;
        for folder in folder_and_ancestors(path) {
            if !self.section(FOLDERS).contains_key(folder) {
                self.set_entry(FOLDERS, folder, &Folder::default())?;
            }
        }
        Ok(())
    }

    /// Remove a folder's entry (not the ones inside it). Returns whether it existed.
    pub fn remove_folder(&mut self, path: &str) -> bool {
        self.section(FOLDERS).remove(path).is_some()
    }

    /// Move a folder entry to another path, keeping its settings and comments.
    /// If `new` has an entry already, that one wins and `old`'s is dropped.
    pub fn move_folder(&mut self, old: &str, new: &str) -> Result<()> {
        validate_folder_path(new)?;
        let section = self.section(FOLDERS);
        if let Some(item) = section.remove(old)
            && !section.contains_key(new)
        {
            section.insert(new, item);
        }
        Ok(())
    }

    /// Replace the `[appearance]` section. Default settings remove it.
    pub fn set_appearance(&mut self, appearance: &Appearance) -> Result<()> {
        appearance.validate()?;
        if appearance.is_default() {
            self.doc.remove(APPEARANCE);
            return Ok(());
        }
        let rendered = toml::to_string(appearance).context("serializing [appearance]")?;
        let table = rendered
            .parse::<DocumentMut>()
            .context("re-parsing serialized [appearance]")?
            .as_table()
            .clone();
        match self.doc.get_mut(APPEARANCE) {
            Some(Item::Table(existing)) => merge_table(existing, table),
            _ => {
                self.doc.insert(APPEARANCE, Item::Table(table));
            }
        }
        Ok(())
    }

    fn set_entry(&mut self, section: &str, name: &str, value: &impl Serialize) -> Result<()> {
        let rendered = toml::to_string(value).context("serializing config entry")?;
        let mut table = rendered
            .parse::<DocumentMut>()
            .context("re-parsing serialized config entry")?
            .as_table()
            .clone();
        follow_parent(&mut table);
        let section = self.section(section);
        match section.get_mut(name) {
            // Edit the entry in place, so comments in and around it survive.
            Some(Item::Table(existing)) => merge_table(existing, table),
            _ => {
                section.insert(name, Item::Table(table));
            }
        }
        Ok(())
    }

    pub fn save(&self) -> Result<()> {
        let text = self.doc.to_string();
        // Never write something we can't read back.
        let parsed: Config = toml::from_str(&text).context("refusing to save an invalid config")?;
        parsed.validate()?;
        if let Some(dir) = self.path.parent() {
            fs::create_dir_all(dir).with_context(|| format!("creating {}", dir.display()))?;
        }
        let tmp = self.path.with_extension("toml.tmp");
        fs::write(&tmp, text).with_context(|| format!("writing {}", tmp.display()))?;
        fs::rename(&tmp, &self.path).with_context(|| format!("replacing {}", self.path.display()))
    }

    fn section(&mut self, key: &str) -> &mut Table {
        let item = self.doc.entry(key).or_insert_with(|| {
            let mut table = Table::new();
            table.set_implicit(true);
            Item::Table(table)
        });
        if !item.is_table() {
            *item = Item::Table(Table::new());
        }
        item.as_table_mut().expect("just made sure it is a table")
    }
}

/// Have the tables inside `table` written right after it. They come with the
/// place they had in the text they were parsed from, which would put them
/// somewhere else in this file.
fn follow_parent(table: &mut Table) {
    for (_, item) in table.iter_mut() {
        if let Item::Table(inner) = item {
            inner.set_position(None);
            follow_parent(inner);
        }
    }
}

/// Make `old` hold exactly the keys and values of `new`. Keys both have keep
/// their place and their comments; keys only `new` has go at the end; keys
/// only `old` has are removed. A table written on one line (`{ a = 1 }`) stays so.
fn merge_table(old: &mut dyn TableLike, new: Table) {
    let gone: Vec<String> = old
        .iter()
        .map(|(key, _)| key.to_owned())
        .filter(|key| !new.contains_key(key))
        .collect();
    for key in gone {
        old.remove(&key);
    }
    for (key, item) in new {
        match (old.get_mut(&key), item) {
            (Some(Item::Value(old_value)), Item::Value(mut value)) => {
                *value.decor_mut() = old_value.decor().clone();
                *old_value = value;
            }
            (Some(old_item), Item::Table(table)) if old_item.is_table_like() => {
                if let Some(old_table) = old_item.as_table_like_mut() {
                    merge_table(old_table, table);
                }
            }
            (_, item) => {
                old.insert(&key, item);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn profile_with(f: impl FnOnce(&mut Profile)) -> Profile {
        let mut profile = Profile::new(ToolId::Claude);
        f(&mut profile);
        profile
    }

    #[test]
    fn missing_file_is_empty_config() {
        let tmp = tempfile::tempdir().unwrap();
        let config = Config::load(&tmp.path().join("nope.toml")).unwrap();
        assert!(config.profiles.is_empty());
    }

    #[test]
    fn tui_section_is_read_and_checked() {
        let config: Config =
            toml::from_str("[tui]\nprefix = \"ctrl+q\"\nshell = \"pwsh\"\n").unwrap();
        config.validate().unwrap();
        assert_eq!(config.tui.prefix.as_deref(), Some("ctrl+q"));
        assert_eq!(config.tui.shell.as_deref(), Some("pwsh"));

        let bad: Config = toml::from_str("[tui]\nprefix = \"ctrl+c\"\n").unwrap();
        assert!(matches!(bad.validate(), Err(ConfigError::BadTuiSetting(_))));
        assert!(toml::from_str::<Config>("[tui]\ncolour = 1\n").is_err());
    }

    #[test]
    fn editing_keeps_the_tui_section() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("config.toml");
        fs::write(&path, "[tui]\n# my key\nprefix = \"ctrl+q\"\n").unwrap();
        let mut file = ConfigFile::open(&path).unwrap();
        file.set_workspace("api", &Workspace::new(tmp.path().to_path_buf()))
            .unwrap();
        file.save().unwrap();
        let text = fs::read_to_string(&path).unwrap();
        assert!(text.contains("# my key\nprefix = \"ctrl+q\""));
        assert!(Config::load(&path).unwrap().workspaces.contains_key("api"));
    }

    #[test]
    fn set_save_load_round_trip() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("config.toml");
        let work = profile_with(|p| {
            p.cwd = Some(PathBuf::from("D:/work"));
            p.config_dir = Some(PathBuf::from("D:/claude-work"));
            p.args = vec!["--verbose".into()];
            p.env.insert("FOO".into(), "bar".into());
        });

        let mut file = ConfigFile::open(&path).unwrap();
        file.set_profile("work", &work).unwrap();
        file.save().unwrap();

        let config = Config::load(&path).unwrap();
        assert_eq!(config.profile("work").unwrap(), &work);
    }

    #[test]
    fn editing_keeps_hand_written_comments() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("config.toml");
        fs::write(
            &path,
            "# my notes\n[profiles.home]\ntool = \"gemini\" # personal\n",
        )
        .unwrap();

        let mut file = ConfigFile::open(&path).unwrap();
        file.set_profile("work", &Profile::new(ToolId::Claude))
            .unwrap();
        file.save().unwrap();

        let text = fs::read_to_string(&path).unwrap();
        assert!(text.contains("# my notes"), "{text}");
        assert!(text.contains("# personal"), "{text}");
        assert_eq!(Config::load(&path).unwrap().profiles.len(), 2);
    }

    #[test]
    fn remove_profile() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("config.toml");
        let mut file = ConfigFile::open(&path).unwrap();
        file.set_profile("a", &Profile::new(ToolId::Claude))
            .unwrap();
        assert!(file.remove_profile("a"));
        assert!(!file.remove_profile("a"));
    }

    fn abs(path: &str) -> PathBuf {
        std::path::absolute(path).unwrap()
    }

    #[test]
    fn workspaces_round_trip_and_may_share_a_folder() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("config.toml");
        let mut api = Workspace::new(abs("work/api"));
        api.icon = Some("🚀".into());
        api.color = Some("blue".into());
        let review = Workspace::new(abs("work/api"));

        let mut file = ConfigFile::open(&path).unwrap();
        file.set_workspace("api", &api).unwrap();
        file.set_workspace("api-review", &review).unwrap();
        file.save().unwrap();

        let config = Config::load(&path).unwrap();
        assert_eq!(config.workspace("api").unwrap(), &api);
        assert_eq!(config.workspace("api-review").unwrap().dir, api.dir);
        assert_eq!(api.label("api"), "🚀 api");
        let mut star = Workspace::new(abs("x"));
        star.icon = Some("star".into());
        assert_eq!(star.label("s"), "★ s");
        assert_eq!(review.label("api-review"), "api-review");
    }

    #[test]
    fn rename_workspace_keeps_settings_and_comments() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("config.toml");
        let dir = abs("work/api").display().to_string().replace('\\', "/");
        fs::write(
            &path,
            format!("[workspaces.old]\ndir = \"{dir}\"\ncolor = \"green\" # my pick\n"),
        )
        .unwrap();

        let mut file = ConfigFile::open(&path).unwrap();
        file.rename_workspace("old", "new").unwrap();
        file.save().unwrap();

        let text = fs::read_to_string(&path).unwrap();
        assert!(text.contains("# my pick"), "{text}");
        let config = Config::load(&path).unwrap();
        assert!(config.workspace("old").is_err());
        assert_eq!(
            config.workspace("new").unwrap().color.as_deref(),
            Some("green")
        );
    }

    #[test]
    fn rename_refuses_to_clobber_or_use_a_bad_name() {
        let tmp = tempfile::tempdir().unwrap();
        let mut file = ConfigFile::open(&tmp.path().join("config.toml")).unwrap();
        file.set_workspace("a", &Workspace::new(abs("x"))).unwrap();
        file.set_workspace("b", &Workspace::new(abs("x"))).unwrap();
        assert!(file.rename_workspace("a", "b").is_err());
        assert!(file.rename_workspace("a", "bad name").is_err());
        assert!(file.rename_workspace("missing", "c").is_err());
    }

    #[test]
    fn workspace_validation() {
        let ok = Workspace::new(abs("x"));
        assert!(ok.validate("w").is_ok());

        let relative = Workspace::new(PathBuf::from("relative/dir"));
        assert!(relative.validate("w").is_err());

        for icon in ["", "123456789", "a;b", "a\nb"] {
            let mut ws = Workspace::new(abs("x"));
            ws.icon = Some(icon.into());
            assert!(
                ws.validate("w").is_err(),
                "icon {icon:?} should be rejected"
            );
        }
        for color in ["notacolor", "#12345", "#gggggg"] {
            let mut ws = Workspace::new(abs("x"));
            ws.color = Some(color.into());
            assert!(
                ws.validate("w").is_err(),
                "color {color:?} should be rejected"
            );
        }
        let mut ws = Workspace::new(abs("x"));
        ws.icon = Some("⚙️".into());
        ws.color = Some("#1E90FF".into());
        assert!(ws.validate("w").is_ok());
    }

    fn tool(tool: ToolId, profile: Option<&str>) -> Launch {
        Launch::Tool {
            tool,
            profile: profile.map(str::to_owned),
        }
    }

    #[test]
    fn layout_and_panes_are_read_as_label_strings() {
        let dir = abs("work/api").display().to_string();
        let text = format!(
            "[workspaces.api]\ndir = '{dir}'\nlayout = \"main-side\"\n\
             panes = [\"claude:work\", \"shell\", \"gemini\"]\n"
        );
        let config: Config = toml::from_str(&text).unwrap();
        config.validate().unwrap();
        let ws = config.workspace("api").unwrap();
        assert_eq!(ws.layout(), Layout::MainSide);
        assert!(ws.has_layout());
        assert_eq!(
            ws.pane_launches(),
            [
                tool(ToolId::Claude, Some("work")),
                Launch::Shell,
                tool(ToolId::Gemini, None)
            ]
        );
        // A missing profile isn't an error when loading: only starting that pane fails.
        assert!(config.profiles.is_empty());
        assert_eq!(config.workspaces_using_profile("work"), ["api"]);
        assert!(config.workspaces_using_profile("home").is_empty());

        for bad in [
            "layout = \"diagonal\"",
            "panes = [\"bash\"]",
            "panes = [\"claude:bad name\"]",
            "panes = [{ kind = \"shell\" }]",
        ] {
            let text = format!("[workspaces.api]\ndir = '{dir}'\n{bad}\n");
            assert!(
                toml::from_str::<Config>(&text).is_err(),
                "{bad} should fail"
            );
        }
    }

    #[test]
    fn no_layout_means_one_shell() {
        let ws = Workspace::new(abs("x"));
        assert_eq!(ws.layout(), Layout::Single);
        assert!(!ws.has_layout());
        assert_eq!(ws.pane_launches(), [Launch::Shell]);

        let mut grid = Workspace::new(abs("x"));
        grid.layout = Some(Layout::Grid);
        assert!(grid.has_layout());
        assert_eq!(grid.pane_launches(), vec![Launch::Shell; 4]);
    }

    #[test]
    fn pane_count_must_match_the_layout() {
        let mut ws = Workspace::new(abs("x"));
        ws.layout = Some(Layout::Columns);
        ws.panes = vec![tool(ToolId::Claude, None)];
        let err = ws.validate("api").unwrap_err().to_string();
        assert!(err.contains("has 2 panes, but 1 was given"), "{err}");

        ws.panes.push(Launch::Shell);
        ws.validate("api").unwrap();

        // Panes without a layout are for the single layout.
        ws.layout = None;
        assert!(ws.validate("api").is_err());
        ws.panes.pop();
        ws.validate("api").unwrap();

        ws.panes = vec![tool(ToolId::Claude, Some("not ok"))];
        assert!(ws.validate("api").is_err());
        let not_ok = "not ok".to_owned();
        ws.panes = vec![Launch::Command { name: not_ok }];
        assert!(ws.validate("api").is_err());
    }

    #[test]
    fn writing_a_layout_keeps_comments_and_key_order() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("config.toml");
        // `dir = ...` exactly as CLI Workspaces writes it on this platform.
        let dir = toml::to_string(&Workspace::new(abs("work/api"))).unwrap();
        let dir = dir.trim_end();
        fs::write(
            &path,
            format!(
                "# my workspaces\n[workspaces.api] # the backend\n# where it lives\n\
                 {dir}\ncolor = \"green\" # my pick\n\n[workspaces.docs]\n{dir}\n"
            ),
        )
        .unwrap();

        let mut ws = Config::load(&path)
            .unwrap()
            .workspace("api")
            .unwrap()
            .clone();
        ws.layout = Some(Layout::Grid);
        ws.panes = vec![
            tool(ToolId::Claude, Some("work")),
            Launch::Shell,
            tool(ToolId::Gemini, None),
            Launch::Shell,
        ];
        let mut file = ConfigFile::open(&path).unwrap();
        file.set_workspace("api", &ws).unwrap();
        file.save().unwrap();

        let text = fs::read_to_string(&path).unwrap();
        let expected = format!(
            "# my workspaces\n[workspaces.api] # the backend\n# where it lives\n\
             {dir}\ncolor = \"green\" # my pick\nlayout = \"grid\"\n\
             panes = [\"claude:work\", \"shell\", \"gemini\", \"shell\"]\n\n\
             [workspaces.docs]\n{dir}\n"
        );
        assert_eq!(text, expected);
        assert_eq!(Config::load(&path).unwrap().workspace("api").unwrap(), &ws);

        // And back: the keys go away, everything else stays.
        ws.layout = None;
        ws.panes.clear();
        let mut file = ConfigFile::open(&path).unwrap();
        file.set_workspace("api", &ws).unwrap();
        file.save().unwrap();
        let text = fs::read_to_string(&path).unwrap();
        assert!(
            !text.contains("layout") && !text.contains("panes"),
            "{text}"
        );
        assert!(text.contains("# the backend\n# where it lives\n"), "{text}");
        assert!(text.contains("color = \"green\" # my pick\n"), "{text}");
    }

    #[test]
    fn rejects_bad_profile_names() {
        for name in ["", "has space", "slash/name", "dot.name"] {
            assert!(
                validate_profile_name(name).is_err(),
                "{name:?} should be rejected"
            );
        }
        assert!(validate_profile_name("work_2-b").is_ok());
    }

    #[test]
    fn rejects_secret_looking_env_names() {
        for var in [
            "ANTHROPIC_API_KEY",
            "openai_api_key",
            "GH_TOKEN",
            "MY_SECRET",
            "DB_PASSWORD",
            "AWS_SECRET_ACCESS_KEY",
            "SOME_KEY",
        ] {
            let p = profile_with(|p| {
                p.env.insert(var.into(), "x".into());
            });
            assert!(
                matches!(p.validate("x"), Err(ConfigError::LooksSecret { .. })),
                "{var} should be rejected"
            );
        }
        let fine = profile_with(|p| {
            p.env
                .insert("NODE_OPTIONS".into(), "--max-old-space-size=4096".into());
            p.env.insert("KEYBOARD".into(), "us".into());
        });
        assert!(fine.validate("x").is_ok());
    }

    #[test]
    fn rejects_token_looking_values_and_args() {
        let value = profile_with(|p| {
            p.env
                .insert("HARMLESS".into(), "ghp_abcdefghijklmnop".into());
        });
        assert!(value.validate("x").is_err());

        for args in [
            vec!["--api-key", "x"],
            vec!["--token=abc"],
            vec!["sk-ant-abcdefghijkl"],
        ] {
            let p = profile_with(|p| p.args = args.iter().map(|a| a.to_string()).collect());
            let err = p.validate("x").unwrap_err().to_string();
            assert!(
                !err.contains("abcdefghijkl"),
                "error must not echo the secret: {err}"
            );
        }

        let fine =
            profile_with(|p| p.args = vec!["--verbose".into(), "--model".into(), "opus".into()]);
        assert!(fine.validate("x").is_ok());
    }

    fn save_command(name: &str, line: &str) -> Result<(), ConfigError> {
        let mut ws = Workspace::new(abs("work/api"));
        ws.commands.insert(name.into(), line.into());
        ws.validate("api")
    }

    #[test]
    fn rejects_a_secret_in_a_command_and_shows_4_characters_of_it() {
        for (line, shown) in [
            ("deploy --api-key=hunter2-abcdef", "--ap"),
            ("deploy --token hunter2-abcdef", "--to"),
            ("deploy \"--password=hunter2\"", "--pa"),
            ("curl https://me:ghp_hunter2abcdef@example.com", "ghp_"),
            ("echo hi&&deploy 'sk-hunter2-abcdef'", "sk-h"),
            ("set API_KEY=hunter2&& npm start", "API_"),
            ("$env:GH_TOKEN = 'hunter2'; npm start", "GH_T"),
        ] {
            let err = save_command("dev", line).expect_err(line).to_string();
            assert!(err.contains(r#"workspace "api", command "dev""#), "{err}");
            assert!(err.contains(&format!("\"{shown}...\" looks like")), "{err}");
            assert!(!err.contains("unter2"), "{err}");
        }
        for line in [
            "npm run dev -- --port=8080 --host 0.0.0.0",
            // Named, not there: it's in the user's own environment.
            "echo %API_KEY% && echo \"$GH_TOKEN\"",
            "risk-assessment-report --keyboard=us",
        ] {
            assert_eq!(save_command("dev", line), Ok(()), "{line}");
        }
    }

    #[test]
    fn rejects_a_command_name_that_looks_like_a_secret() {
        // `--command "API_KEY=hunter2 npm start"`, with the command's own name forgotten.
        for (name, shown) in [
            ("API_KEY", "API_"),
            ("ghp_hunter2abcdef", "ghp_"),
            ("deploy --token", "--to"),
        ] {
            let err = save_command(name, "npm start").unwrap_err().to_string();
            assert!(err.contains(&format!("\"{shown}...\" looks like")), "{err}");
            assert!(!err.contains(name), "{err}");
        }
    }

    #[test]
    fn rejects_a_command_that_starts_a_cli_and_points_to_profiles() {
        for (line, tool) in [
            (r#"claude -p "go on""#, "claude"),
            ("claude", "claude"),
            ("Claude.EXE --continue", "claude"),
            ("gemini.cmd", "gemini"),
            ("copilot&echo done", "copilot"),
            (r"C:\Users\me\.local\bin\claude.exe -c", "claude"),
            (r#""C:\Program Files\x\codex.exe" exec x"#, "codex"),
            ("/usr/local/bin/codex exec x", "codex"),
            ("& 'C:\\my tools\\claude.exe' -c", "claude"),
            ("(claude -c)", "claude"),
        ] {
            let err = save_command("go", line).expect_err(line).to_string();
            assert!(err.contains(r#"workspace "api": command "go""#), "{err}");
            assert!(
                err.contains(&format!("cliws profile add <name> --tool {tool}")),
                "{err}"
            );
        }
        // Another program, or a CLI's name that isn't what is started.
        for line in [
            "claude-code-router start",
            "npm run claude",
            r"C:\claude\serve.exe",
            r#""C:\claude code\serve.exe" claude"#,
            "codexx",
        ] {
            assert_eq!(save_command("go", line), Ok(()), "{line}");
        }
    }

    #[test]
    fn rejects_a_command_without_a_usable_name_or_line() {
        for (name, line, why) in [
            (
                "has space",
                "npm test",
                "command name \"has space\" is invalid",
            ),
            ("", "npm test", "command name \"\" is invalid"),
            ("dev", "", "command \"dev\" is empty"),
            ("dev", "  ", "command \"dev\" is empty"),
            (
                "dev",
                "npm test\nnpm start",
                "command \"dev\" must be one line",
            ),
        ] {
            let err = save_command(name, line).unwrap_err().to_string();
            assert!(err.contains(why), "{err}");
        }
    }

    #[test]
    fn a_form_hears_what_is_wrong_with_each_part_of_its_commands() {
        let check = |commands: &[(&str, &str)]| {
            let commands: Vec<_> = commands
                .iter()
                .map(|(name, line)| ((*name).to_owned(), (*line).to_owned()))
                .collect();
            check_commands(&commands)
                .into_iter()
                .map(|problems| [problems.name, problems.line].map(Option::unwrap_or_default))
                .collect::<Vec<_>>()
        };
        let fine = [String::new(), String::new()];
        assert_eq!(
            check(&[("dev", "npm run dev"), (" test ", " npm test ")]),
            [fine.clone(), fine.clone()]
        );

        // Each part has its own answer, also while the other one is still empty.
        let [name, line] = &check(&[("", "claude -p \"go on\"")])[0];
        assert_eq!(
            name,
            "This name is invalid: use 1-64 letters, digits, '-' and '_'"
        );
        assert!(
            line.starts_with("This command starts claude, which isn't a command to save"),
            "{line}"
        );
        assert!(line.contains("cliws profile add"), "{line}");
        let [name, line] = &check(&[("dev", " ")])[0];
        assert_eq!(
            (name.as_str(), line.as_str()),
            ("", "This command is empty")
        );

        // At most 4 characters of a secret, wherever it is.
        let [name, line] = &check(&[("API_KEY=hunter2", "deploy --token=hunter2")])[0];
        assert!(
            name.starts_with("\"API_...\" looks like a key, token or password"),
            "{name}"
        );
        assert!(
            line.starts_with("\"--to...\" looks like a key, token or password"),
            "{line}"
        );
        assert!(!format!("{name}{line}").contains("hunter2"));

        // Two with the same name would save only one of them: the later one says so.
        let taken = ["Another command has this name".to_owned(), String::new()];
        assert_eq!(
            check(&[("dev", "a"), ("Dev", "b"), ("dev ", "c"), ("", "d")])[..3],
            [fine.clone(), fine, taken]
        );
        let empty = check(&[("", "a"), ("", "b")]);
        assert_eq!(empty[0], empty[1], "no name yet isn't the same name");
    }

    #[test]
    fn a_pane_does_not_repeat_the_name_of_a_command_that_looks_like_a_secret() {
        let mut ws = Workspace::new(abs("work/api"));
        let name = "deploy --token=hunter2";
        ws.commands.insert(name.into(), "npm start".into());
        ws.panes = vec![Launch::Command { name: name.into() }];
        let err = ws.validate("api").unwrap_err().to_string();
        assert!(err.contains("\"--to...\" looks like"), "{err}");
        assert!(!err.contains("hunter2"), "{err}");
    }

    #[test]
    fn rejects_config_dir_for_tools_without_an_override() {
        // Copilot CLI has one, but its login may be somewhere else.
        for tool in [ToolId::Gemini, ToolId::Copilot] {
            let mut p = Profile::new(tool);
            p.config_dir = Some(PathBuf::from("x"));
            assert!(matches!(
                p.validate("x"),
                Err(ConfigError::NoConfigDirOverride { .. })
            ));
        }
    }

    #[test]
    fn load_rejects_a_hand_written_api_key() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("config.toml");
        fs::write(
            &path,
            "[profiles.w]\ntool = \"claude\"\nenv = { ANTHROPIC_API_KEY = \"sk\" }\n",
        )
        .unwrap();
        assert!(Config::load(&path).is_err());
    }
}
