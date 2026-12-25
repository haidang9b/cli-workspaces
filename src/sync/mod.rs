//! Config sync: the user's shared files, written into each CLI's own files.
//!
//! [`plan`] compares and writes nothing. [`apply`] writes a plan, each file
//! after a copy of it. Which files a CLI has is in its adapter.

mod backup;
mod commands;
mod compare;
mod comparison;
mod json;
mod markdown;
mod memory;
mod report;
mod secrets;
mod servers;
mod settings;
mod shared;
#[cfg(test)]
mod testing;
mod toml;

use std::path::{Path, PathBuf};
use std::{fs, io};

use crate::adapters::{self, Adapter, ToolId};
use crate::config::{Config, Profile};
use crate::detect;
use crate::paths::{Paths, comparable};

use commands::Start;
pub use commands::{Commands, Shell};
pub use comparison::{Comparison, Outcome, apply_shown, comparison, options};
use memory::{Memory, Servers};
pub use report::{cmd, init_cmd};
pub use servers::{Server, ServerKind};
#[cfg(test)]
pub(crate) fn servers_in(text: &str) -> Vec<Server> {
    servers::parse(text).unwrap()
}
pub use shared::init;

/// Why nothing at all can be done.
#[derive(Debug, thiserror::Error)]
pub enum SyncError {
    #[error("{}: {source}", path.display())]
    Io { path: PathBuf, source: io::Error },
    #[error("{}: {reason}", path.display())]
    Unusable { path: PathBuf, reason: String },
    #[error("{0}")]
    Config(String),
    #[error("profile {name:?}: {reason}")]
    Profile { name: String, reason: String },
    #[error(
        "{}, line {line}: config sync puts this line around your instructions itself. Take it out",
        path.display()
    )]
    Marker { path: PathBuf, line: usize },
    /// `shown` is only the start of it. `instead`: where a variable goes.
    #[error(
        "{}, line {line}: {shown:?} looks like a key, token or password, and CLI Workspaces never \
         stores one. Take it out, and name an environment variable{instead} instead",
        path.display()
    )]
    Secret {
        path: PathBuf,
        line: usize,
        shown: String,
        instead: &'static str,
    },
}

pub type Result<T> = std::result::Result<T, SyncError>;

/// What the user asked for.
#[derive(Debug, Clone, Default)]
pub struct Options {
    /// Only this CLI.
    pub tool: Option<ToolId>,
    /// Only this profile's CLI, in its own config dir.
    pub profile: Option<String>,
    /// Also when it is one CLI or profile, `commands` are only the new ones.
    pub only_new_commands: bool,
}

impl Options {
    /// The command that does the same.
    fn command(&self) -> String {
        match (&self.profile, self.tool) {
            (Some(name), _) => format!("cliws sync --profile {name}"),
            (None, Some(tool)) => format!("cliws sync --tool {tool}"),
            (None, None) => "cliws sync".to_owned(),
        }
    }
}

/// What config sync would do. Nothing is written until [`apply`].
///
/// Not `Debug`, so that it never ends up in a log: it holds all of the user's files.
#[derive(Default)]
pub struct Plan {
    options: Options,
    pub tools: Vec<ToolPlan>,
    /// Profiles with a config dir of their own, which isn't in here.
    pub other_profiles: Vec<String>,
}

/// What it would do for one CLI.
pub struct ToolPlan {
    pub tool: ToolId,
    /// It isn't installed, and the user didn't name it.
    pub skipped: bool,
    /// Those that weren't shown before, or all of them.
    pub commands: Commands,
    pub all_commands: Commands,
    /// What the user should know besides.
    pub notes: Vec<String>,
    pub changes: Vec<Change>,
    /// Its settings file, and the servers there that are ours once it's done,
    /// if those are others than before. With `commands`: its config dir, and
    /// the servers that were shown.
    ours: Option<(PathBuf, Servers)>,
    /// Files that can't be changed safely.
    pub left: Vec<Left>,
}

impl ToolPlan {
    fn new(tool: ToolId, skipped: bool) -> Self {
        Self {
            tool,
            skipped,
            commands: Commands::default(),
            all_commands: Commands::default(),
            notes: Vec::new(),
            changes: Vec::new(),
            ours: None,
            left: Vec::new(),
        }
    }
}

/// One file of a CLI that isn't as the shared files want it.
#[derive(PartialEq)]
pub struct Change {
    pub file: PathBuf,
    /// What is different. Only our own lines: the user's may hold a key.
    pub lines: Vec<Line>,
    /// `None`: it isn't there.
    before: Option<String>,
    after: String,
}

impl Change {
    pub fn is_new(&self) -> bool {
        self.before.is_none()
    }
}

/// A file that isn't as the shared files want it, and why not.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Left {
    pub file: PathBuf,
    pub why: Why,
}

impl Left {
    /// To tell the user.
    fn message(&self) -> String {
        let what = match self.why {
            Why::Untouched(_) | Why::Changed => "Left as it is",
            Why::Incomplete { .. } => "May be incomplete now",
        };
        format!("{what}: {}: {}", self.file.display(), self.why)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum Why {
    /// It wasn't touched. The reason never quotes the file.
    #[error("{0}")]
    Untouched(String),
    /// It wasn't touched, because something else changed it meanwhile.
    #[error("it changed since it was compared")]
    Changed,
    /// Writing it stopped partway.
    #[error("{error}. {}", before(backup.as_deref()))]
    Incomplete {
        error: String,
        backup: Option<PathBuf>,
    },
}

fn before(backup: Option<&Path>) -> String {
    match backup {
        Some(copy) => format!("As it was before, it is in {}", copy.display()),
        None => "It wasn't there before".to_owned(),
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Line {
    Added(String),
    Removed(String),
}

impl Line {
    /// Its sign, and its text without anything that could do something to a
    /// terminal.
    fn shown(&self) -> (char, String) {
        let (sign, text) = match self {
            Self::Added(text) => ('+', text),
            Self::Removed(text) => ('-', text),
        };
        let text = text.replace(|c: char| c.is_control() && c != '\t', "\u{fffd}");
        (sign, text)
    }
}

#[derive(Debug, Default, PartialEq)]
pub struct Applied {
    pub written: Vec<PathBuf>,
    pub left: Vec<Left>,
    /// Where the files are as they were before. `None` when all are new.
    pub backup: Option<PathBuf>,
}

/// Compare the shared files with every CLI's own. `None` when the user has no
/// shared file yet.
pub fn plan(paths: &Paths, options: &Options) -> Result<Option<Plan>> {
    let config = Config::load(&paths.config_file());
    let config = config.map_err(|err| SyncError::Config(format!("{err:#}")))?;
    let profile = match &options.profile {
        Some(name) => Some(Target::of_profile(paths, &config, name, options)?),
        None => None,
    };
    let shared = Shared {
        instructions: shared::instructions(paths)?,
        servers: shared::servers(paths)?,
        memory: Memory::load(paths).map_err(io_at(&paths.sync_file()))?,
    };
    if shared.instructions.is_none() && shared.servers.is_none() {
        return Ok(None);
    }
    let mut plan = Plan {
        options: options.clone(),
        ..Plan::default()
    };
    if let Some(target) = profile {
        plan.tools.push(plan_tool(paths, &target, &shared));
        return Ok(Some(plan));
    }
    for adapter in adapters::all() {
        if options.tool.is_some_and(|only| only != adapter.id()) {
            continue;
        }
        let of_tool = |(_, profile): &(&String, &Profile)| profile.tool == adapter.id();
        for (name, profile) in config.profiles.iter().filter(of_tool) {
            if own_dir(paths, profile).is_some() {
                plan.other_profiles.push(name.clone());
            }
        }
        let installed = || detect::find_binary(adapter.binary_name(), paths).is_some();
        plan.tools.push(if options.tool.is_some() || installed() {
            let target = Target {
                dir: paths.tool_config_dir(adapter.as_ref()),
                start: Start::of(adapter.id(), None),
                has_args: false,
                shows_all: options.tool.is_some() && !options.only_new_commands,
                adapter,
            };
            plan_tool(paths, &target, &shared)
        } else {
            ToolPlan::new(adapter.id(), true)
        });
    }
    Ok(Some(plan))
}

impl Plan {
    fn has_changes(&self) -> bool {
        self.tools.iter().any(|tool| !tool.changes.is_empty())
    }

    /// A CLI with commands that aren't remembered as shown yet.
    fn new_commands(&self) -> Option<&ToolPlan> {
        let is_new = |tool: &&ToolPlan| !tool.commands.lines.is_empty() && tool.ours.is_some();
        self.tools.iter().find(is_new)
    }
}

/// One CLI with the config dir it uses.
struct Target {
    adapter: Box<dyn Adapter>,
    dir: PathBuf,
    /// The words that start it with that dir.
    start: Start,
    /// `start` gives the CLI arguments of the profile's own.
    has_args: bool,
    /// The user asked for this one: then every command is shown.
    shows_all: bool,
}

impl Target {
    fn of_profile(paths: &Paths, config: &Config, name: &str, options: &Options) -> Result<Self> {
        let refuse = |reason: String| SyncError::Profile {
            name: name.to_owned(),
            reason,
        };
        let profile = config.profiles.get(name);
        let profile = profile.ok_or_else(|| {
            refuse("there is no profile with that name. See `cliws profile list`".to_owned())
        })?;
        let adapter = adapters::get(profile.tool);
        let dir = own_dir(paths, profile).ok_or_else(|| {
            refuse(format!(
                "it has no config folder of its own, so {} reads the same files as without it. \
                 Run `cliws sync --tool {}`",
                adapter.display_name(),
                profile.tool
            ))
        })?;
        // The CLI would use the project's own one where that is.
        if let Some(own) = profile.own_tool_dir().filter(|own| !own.is_absolute()) {
            return Err(refuse(format!(
                "its config folder {} isn't a full path, so it is another one in every folder. \
                 Give the profile a full path",
                own.display()
            )));
        }
        if !dir.is_dir() {
            return Err(refuse(format!(
                "its config folder {} isn't there yet. Start {} once with `cliws run {} --profile \
                 {name}`",
                dir.display(),
                adapter.display_name(),
                profile.tool
            )));
        }
        Ok(Self {
            adapter,
            dir,
            start: Start::of(profile.tool, Some(name)),
            has_args: !profile.args.is_empty(),
            shows_all: !options.only_new_commands,
        })
    }
}

/// The config dir that only this profile uses, if it has one.
fn own_dir(paths: &Paths, profile: &Profile) -> Option<PathBuf> {
    let usual = paths.tool_config_dir(adapters::get(profile.tool).as_ref());
    let dir = paths.profile_config_dir(profile)?;
    (comparable(&dir) != comparable(&usual)).then_some(dir)
}

/// What the user wrote, each `None` when that file isn't there, and which
/// servers are ours.
struct Shared {
    instructions: Option<String>,
    servers: Option<Vec<Server>>,
    memory: Memory,
}

fn plan_tool(paths: &Paths, target: &Target, shared: &Shared) -> ToolPlan {
    let Target { adapter, dir, .. } = target;
    let mut plan = ToolPlan::new(adapter.id(), false);
    if let Some(instructions) = &shared.instructions
        && let Some(name) = adapter.instructions_file()
    {
        let file = dir.join(name);
        let change = match leads_to(&file, &shared::instructions_file(paths)) {
            true => Err("it is a link to the shared file itself".to_owned()),
            false => instructions_change(&file, instructions),
        };
        match change {
            Ok(change) => plan.changes.extend(change),
            Err(reason) => plan.left.push(Left {
                file,
                why: Why::Untouched(reason),
            }),
        }
    }
    if let Some(servers) = &shared.servers
        && let Some(kind) = adapter.servers_file()
    {
        let file = dir.join(kind.name);
        let none = Servers::new();
        let ours = shared.memory.servers.get(&memory::place(&file));
        let ours = ours.unwrap_or(&none);
        match settings::compare(&file, &kind, servers, ours) {
            Ok(settings) => {
                plan.changes.extend(settings.change);
                plan.notes.extend(settings.notes);
                // Only what is news, so that another run's isn't put back.
                if settings.ours != *ours {
                    plan.ours = Some((file, settings.ours));
                }
            }
            Err(reason) => plan.left.push(Left {
                file,
                why: Why::Untouched(reason),
            }),
        }
    }
    if let Some(servers) = &shared.servers
        && let Some(kind) = adapter.server_commands()
    {
        let none = Servers::new();
        let shown = shared.memory.servers.get(&memory::place(dir));
        let shown = shown.unwrap_or(&none);
        let compare = |all: bool| {
            let mut found =
                commands::compare(&kind, &target.start, servers, shown, all, Shell::here());
            let commands = &mut found.commands;
            if target.has_args && !commands.lines.is_empty() {
                commands.notes.push(
                    "the profile's own arguments also go to these commands. If one of them fails, \
                     take the arguments out of the profile until you have run it"
                        .to_owned(),
                );
            }
            found
        };
        let (new, all) = (compare(false), compare(true));
        plan.notes.extend(new.notes);
        if new.shown != *shown {
            plan.ours = Some((dir.clone(), new.shown));
        }
        plan.commands = match target.shows_all {
            true => all.commands.clone(),
            false => new.commands,
        };
        plan.all_commands = all.commands;
    }
    if let Some(name) = adapter.instructions_override() {
        let file = dir.join(name);
        let filled = |text: Vec<u8>| !text.trim_ascii().is_empty();
        if fs::read(&file).is_ok_and(filled) {
            plan.notes.push(format!(
                "there is a {}. As long as it isn't empty, that one is read instead",
                file.display()
            ));
        }
    }
    plan
}

fn leads_to(link: &Path, file: &Path) -> bool {
    fs::canonicalize(link).is_ok_and(|link| fs::canonicalize(file).is_ok_and(|file| link == file))
}

/// What has to change in a CLI's instructions file, if anything.
fn instructions_change(
    file: &Path,
    instructions: &str,
) -> std::result::Result<Option<Change>, String> {
    let before = read(file)?;
    let text = before.as_deref().unwrap_or("");
    let after = if instructions.trim().is_empty() {
        markdown::take_out(text)?
    } else {
        markdown::put(text, instructions)?
    };
    if after == text {
        return Ok(None);
    }
    let lines = compare::compare(
        &markdown::shared_lines(text)?,
        &markdown::shared_lines(&after)?,
    );
    Ok(Some(Change {
        file: file.to_owned(),
        lines: without_keys(lines),
        after,
        before,
    }))
}

/// Write what `plan` says, each file after a copy of it. One that can't be
/// written is left, and the others go on.
pub fn apply(paths: &Paths, plan: &Plan) -> Applied {
    // In place, not through a new file, so links and permissions stay.
    apply_with(paths, plan, |file, text| fs::write(file, text))
}

fn apply_with(
    paths: &Paths,
    plan: &Plan,
    write: impl Fn(&Path, &str) -> io::Result<()>,
) -> Applied {
    let mut backup = backup::Backup::new(paths);
    let mut applied = Applied::default();
    for tool in &plan.tools {
        for change in &tool.changes {
            match apply_change(tool.tool, change, &mut backup, &write) {
                Ok(()) => applied.written.push(change.file.clone()),
                Err(why) => applied.left.push(Left {
                    file: change.file.clone(),
                    why,
                }),
            }
        }
    }
    applied.backup = backup.finish();
    if let Err(err) = remember(paths, plan, &applied.left) {
        applied.left.push(Left {
            file: paths.sync_file(),
            why: Why::Untouched(err.to_string()),
        });
    }
    tracing::info!(
        written = applied.written.len(),
        left = applied.left.len(),
        "config sync"
    );
    applied
}

/// Which servers are ours now, in the files that are as planned.
fn remember(paths: &Paths, plan: &Plan, left: &[Left]) -> io::Result<()> {
    let before = Memory::load(paths)?;
    let mut now = before.clone();
    for (file, ours) in plan.tools.iter().filter_map(|tool| tool.ours.as_ref()) {
        if left.iter().any(|left| left.file == *file) {
            continue;
        }
        now.servers.insert(memory::place(file), ours.clone());
    }
    now.servers.retain(|_, servers| !servers.is_empty());
    if now == before {
        return Ok(());
    }
    now.save(paths)
}

fn apply_change(
    tool: ToolId,
    change: &Change,
    backup: &mut backup::Backup,
    write: impl Fn(&Path, &str) -> io::Result<()>,
) -> std::result::Result<(), Why> {
    let file = &change.file;
    let untouched = |err: io::Error| Why::Untouched(err.to_string());
    // The CLI, an editor or another cliws may have written it meanwhile.
    let now = read(file).map_err(Why::Untouched)?;
    if now.as_ref() == Some(&change.after) {
        return Ok(()); // done already, through a link from another CLI's file
    }
    if now != change.before {
        return Err(Why::Changed);
    }
    if change.is_new() {
        if let Some(dir) = file.parent() {
            fs::create_dir_all(dir).map_err(untouched)?;
        }
        return write(file, &change.after).map_err(|err| match file.exists() {
            true => Why::Incomplete {
                error: err.to_string(),
                backup: None,
            },
            false => untouched(err),
        });
    }
    // One that can't be written needs no backup either.
    let writable = fs::OpenOptions::new().write(true).open(file);
    drop(writable.map_err(untouched)?);
    let copy = backup
        .copy(tool, file)
        .map_err(|err| Why::Untouched(format!("no copy of it could be made first ({err})")))?;
    write(file, &change.after).map_err(|err| Why::Incomplete {
        error: err.to_string(),
        backup: Some(copy),
    })
}

/// What was in our part may have been typed there by the user, a key as well.
fn without_keys(lines: Vec<Line>) -> Vec<Line> {
    let mut in_key = false; // in the middle of a private key, which has many lines
    let mut shown = Vec::new();
    for line in lines {
        match &line {
            Line::Removed(text) if in_key => in_key = !text.contains("-----END"),
            Line::Removed(text) if secrets::find(text).is_some() => {
                in_key = text.contains("-----BEGIN") && !text.contains("-----END");
                let hidden = "(not shown: this line looks like it has a key in it)";
                shown.push(Line::Removed(hidden.to_owned()));
            }
            _ => shown.push(line),
        }
    }
    shown
}

fn io_at(path: &Path) -> impl FnOnce(io::Error) -> SyncError {
    let path = path.to_owned();
    move |source| SyncError::Io { path, source }
}

/// The text in `file`, or `None` if it isn't there. The error says why not.
fn read(file: &Path) -> std::result::Result<Option<String>, String> {
    match fs::read(file) {
        Ok(bytes) => String::from_utf8(bytes)
            .map(Some)
            .map_err(|_| "it isn't written in UTF-8".to_owned()),
        Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(err) => Err(err.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::testing::{Home, added, put, removed, text_of};
    use super::*;

    #[test]
    fn without_a_shared_file_there_is_nothing_to_plan() {
        let nothing = plan(&Home::new().paths, &Options::default());
        assert!(nothing.unwrap().is_none());
    }

    #[test]
    fn a_plan_writes_nothing() {
        let home = Home::new();
        home.share("Be brief.\n");
        assert_eq!(home.changes().len(), 1);
        assert!(!home.paths.home.exists());
        assert!(!home.paths.data_dir.exists());
    }

    #[test]
    fn a_plan_shows_the_lines_that_change_and_none_of_the_users_own() {
        let home = Home::new();
        put(&home.claude_md(), "My key is ghp_hunter2hunter2.\n");
        home.share("Be brief.\nUse tabs.\nTest first.\n");
        let new = home.changes().remove(0);
        assert_eq!(new.file, home.claude_md());
        assert_eq!(
            new.lines,
            [
                added("<!-- cliws:begin -->"),
                added("Be brief."),
                added("Use tabs."),
                added("Test first."),
                added("<!-- cliws:end -->"),
            ]
        );
        home.apply();

        home.share("Be brief.\nUse spaces.\nTest first.\nAsk.\n");
        assert_eq!(
            home.changes().remove(0).lines,
            [removed("Use tabs."), added("Use spaces."), added("Ask.")]
        );
    }

    #[test]
    fn a_new_file_is_made_and_has_no_backup() {
        let home = Home::new();
        home.share("Be brief.\n");
        let applied = home.apply();
        assert_eq!(
            applied,
            Applied {
                written: vec![home.claude_md()],
                ..Applied::default()
            }
        );
        assert_eq!(
            text_of(&home.claude_md()),
            "<!-- cliws:begin -->\nBe brief.\n<!-- cliws:end -->\n"
        );
        assert_eq!(home.backups(), [""; 0]);
    }

    #[test]
    fn a_file_is_copied_before_it_changes() {
        let home = Home::new();
        put(&home.claude_md(), "# Mine\r\n");
        home.share("Be brief.");
        let backup = home.apply().backup.unwrap();
        assert_eq!(
            text_of(&backup.join("claude").join("CLAUDE.md")),
            "# Mine\r\n"
        );
        assert_eq!(
            text_of(&home.claude_md()),
            "<!-- cliws:begin -->\r\nBe brief.\r\n<!-- cliws:end -->\r\n\r\n# Mine\r\n"
        );
    }

    #[test]
    fn a_file_that_cannot_be_copied_is_not_written() {
        let home = Home::new();
        put(&home.claude_md(), "# Mine\n");
        home.share("Be brief.");
        put(
            &home.paths.backups_dir(),
            "a file where the directory should be",
        );
        let applied = home.apply();
        assert_eq!((applied.written.len(), applied.left.len()), (0, 1));
        assert_eq!(text_of(&home.claude_md()), "# Mine\n");
    }

    #[test]
    fn once_applied_there_is_nothing_left_to_do() {
        let home = Home::new();
        put(&home.claude_md(), "# Mine\n");
        home.share("Be brief.");
        home.apply();
        let backups = home.backups();
        assert_eq!(backups.len(), 1);

        assert!(home.changes().is_empty());
        assert_eq!(home.apply(), Applied::default());
        assert_eq!(home.backups(), backups);
    }

    #[test]
    fn the_last_10_backups_are_kept_and_nothing_else_is_deleted() {
        let home = Home::new();
        put(&home.claude_md(), "# Mine\n");
        let old = |day: u32| format!("2025-01-{day:02}T10-00-00Z");
        for name in (1..=12)
            .map(old)
            .chain(["mine".to_owned(), "2025-01-01".to_owned()])
        {
            put(
                &home.paths.backups_dir().join(name).join("claude/CLAUDE.md"),
                "old",
            );
        }
        put(
            &home.paths.backups_dir().join("2025-01-01T10-00-00Z.txt"),
            "a note",
        );

        home.share("Be brief.");
        let newest = home.apply().backup.unwrap();
        let mut expected: Vec<String> = (4..=12).map(old).collect();
        expected.extend(["2025-01-01", "2025-01-01T10-00-00Z.txt", "mine"].map(str::to_owned));
        expected.push(newest.file_name().unwrap().to_str().unwrap().to_owned());
        expected.sort();
        assert_eq!(home.backups(), expected);
    }

    #[test]
    fn two_runs_in_the_same_second_have_a_backup_each() {
        let home = Home::new();
        put(&home.claude_md(), "# Mine\n");
        for text in ["One.", "Two.", "Three."] {
            home.share(text);
            home.apply();
        }
        assert_eq!(home.backups().len(), 3);
    }

    #[test]
    fn with_a_key_in_the_shared_file_there_is_no_plan() {
        let home = Home::new();
        put(&home.claude_md(), "# Mine\n");
        home.share("Use ghp_hunter2hunter2.");
        assert!(matches!(
            plan(&home.paths, &Options::default()),
            Err(SyncError::Secret { .. })
        ));
    }

    #[test]
    fn a_line_with_a_key_that_goes_away_is_not_shown() {
        let home = Home::new();
        put(
            &home.claude_md(),
            "<!-- cliws:begin -->\nThe password: hunter2x\nUse tabs.\n<!-- cliws:end -->\n",
        );
        home.share("Be brief.");
        assert_eq!(
            home.changes().remove(0).lines,
            [
                removed("(not shown: this line looks like it has a key in it)"),
                removed("Use tabs."),
                added("Be brief."),
            ]
        );
    }

    #[test]
    fn a_file_that_cannot_be_written_gets_no_backup() {
        let home = Home::new();
        put(&home.claude_md(), "# Mine\n");
        home.share("Be brief.");
        let read_only = |yes| {
            let mut permissions = fs::metadata(home.claude_md()).unwrap().permissions();
            permissions.set_readonly(yes);
            fs::set_permissions(home.claude_md(), permissions).unwrap();
        };
        read_only(true);
        let applied = home.apply();
        read_only(false);
        assert_eq!((applied.written.len(), applied.left.len()), (0, 1));
        assert_eq!(text_of(&home.claude_md()), "# Mine\n");
        assert_eq!(home.backups(), [""; 0]);
    }

    #[test]
    fn when_writing_fails_halfway_the_message_says_where_the_backup_is() {
        let home = Home::new();
        put(&home.claude_md(), "# Mine\n");
        home.share("Be brief.");
        let full = |file: &Path, _: &str| {
            fs::write(file, "# M").unwrap();
            Err(io::Error::other("the disk is full"))
        };
        let applied = apply_with(&home.paths, &home.plan(), full);
        assert_eq!(applied.written, [""; 0].map(PathBuf::from));
        let backups = home.backups();
        assert_eq!(backups.len(), 1);
        let backup = home.paths.backups_dir().join(&backups[0]);
        assert_eq!(
            applied.left[0].why,
            Why::Incomplete {
                error: "the disk is full".to_owned(),
                backup: Some(backup.clone()),
            }
        );
        assert_eq!(text_of(&backup.join("claude/CLAUDE.md")), "# Mine\n");
    }

    #[test]
    fn when_one_file_cannot_be_written_the_others_still_are() {
        let home = Home::new();
        home.install("codex");
        home.share("Be brief.");
        let write = |file: &Path, text: &str| {
            fs::write(file, text)?;
            match file.ends_with("CLAUDE.md") {
                true => Err(io::Error::other("the disk is full")),
                false => Ok(()),
            }
        };
        let applied = apply_with(&home.paths, &home.plan(), write);
        assert_eq!(applied.written, [home.paths.in_home(".codex/AGENTS.md")]);
        let left = [Left {
            file: home.claude_md(),
            why: Why::Incomplete {
                error: "the disk is full".to_owned(),
                backup: None,
            },
        }];
        assert_eq!(applied.left, left);
    }

    #[test]
    fn two_clis_can_share_one_file() {
        let home = Home::new();
        home.install("codex");
        put(&home.claude_md(), "# Mine\n");
        let codex = home.paths.in_home(".codex/AGENTS.md");
        fs::create_dir_all(codex.parent().unwrap()).unwrap();
        fs::hard_link(home.claude_md(), &codex).unwrap();
        home.share("Be brief.");
        let applied = home.apply();
        assert_eq!(applied.left, []);
        assert_eq!(text_of(&codex).matches("Be brief.").count(), 1);
        assert!(home.changes().is_empty());
    }

    #[test]
    fn a_private_key_that_goes_away_is_not_shown_at_all() {
        let home = Home::new();
        put(
            &home.claude_md(),
            "<!-- cliws:begin -->\nOld.\n-----BEGIN RSA PRIVATE KEY-----\nhunter2\n\
             hunter2\n-----END RSA PRIVATE KEY-----\nOlder.\n<!-- cliws:end -->\n",
        );
        home.share("Be brief.");
        let hidden = "(not shown: this line looks like it has a key in it)";
        assert_eq!(
            home.changes().remove(0).lines,
            [
                removed("Old."),
                removed(hidden),
                removed("Older."),
                added("Be brief."),
            ]
        );
    }

    #[test]
    fn the_backup_just_made_is_never_the_one_deleted() {
        let home = Home::new();
        put(&home.claude_md(), "# Mine\n");
        // The clock was ahead for a while.
        for day in 1..=12 {
            fs::create_dir_all(
                home.paths
                    .backups_dir()
                    .join(format!("2999-01-{day:02}T10-00-00Z")),
            )
            .unwrap();
        }
        home.share("Be brief.");
        let backup = home.apply().backup.unwrap();
        assert_eq!(text_of(&backup.join("claude/CLAUDE.md")), "# Mine\n");
    }

    #[test]
    fn a_link_among_the_backups_and_what_it_leads_to_stay() {
        let home = Home::new();
        put(&home.claude_md(), "# Mine\n");
        let elsewhere = home.paths.home.join("elsewhere");
        put(&elsewhere.join("mine.txt"), "mine");
        let link = home.paths.backups_dir().join("2020-01-01T10-00-00Z");
        fs::create_dir_all(home.paths.backups_dir()).unwrap();
        assert!(crate::files::testing::link_dir(&elsewhere, &link));
        for day in 1..=12 {
            let old = format!("2025-01-{day:02}T10-00-00Z");
            fs::create_dir(home.paths.backups_dir().join(old)).unwrap();
        }
        home.share("Be brief.");
        home.apply();
        // The last 10, and the link.
        assert_eq!(home.backups().len(), 11);
        assert_eq!(text_of(&link.join("mine.txt")), "mine");
    }

    #[test]
    fn every_installed_cli_gets_the_instructions_in_its_own_file() {
        let home = Home::new();
        for name in ["copilot", "gemini", "codex"] {
            home.install(name);
        }
        home.share("Be brief.");
        let files = [
            ".claude/CLAUDE.md",
            ".copilot/copilot-instructions.md",
            ".gemini/GEMINI.md",
            ".codex/AGENTS.md",
        ]
        .map(|file| home.paths.in_home(file));
        assert_eq!(home.apply().written, files);
        for file in &files {
            assert!(
                text_of(file).contains("\nBe brief.\n"),
                "{}",
                file.display()
            );
        }
    }

    #[test]
    fn a_cli_that_is_not_installed_is_skipped_unless_it_is_named() {
        let home = Home::new();
        home.install("gemini");
        home.share("Be brief.");
        let plan = home.plan();
        let seen: Vec<_> = plan
            .tools
            .iter()
            .map(|tool| (tool.tool, tool.skipped, tool.changes.len()))
            .collect();
        assert_eq!(
            seen,
            [
                (ToolId::Claude, false, 1),
                (ToolId::Copilot, true, 0),
                (ToolId::Gemini, false, 1),
                (ToolId::Codex, true, 0),
            ]
        );

        let named = Options {
            tool: Some(ToolId::Codex),
            ..Options::default()
        };
        let plan = super::plan(&home.paths, &named).unwrap().unwrap();
        assert_eq!(plan.tools.len(), 1);
        assert_eq!(
            apply(&home.paths, &plan).written,
            [home.paths.in_home(".codex/AGENTS.md")]
        );
    }

    #[test]
    fn an_empty_shared_file_takes_out_what_was_written() {
        let home = Home::new();
        put(&home.claude_md(), "# Mine\n");
        home.share("Be brief.");
        home.apply();
        home.share("\n");
        assert_eq!(
            home.changes().remove(0).lines,
            [
                removed("<!-- cliws:begin -->"),
                removed("Be brief."),
                removed("<!-- cliws:end -->"),
            ]
        );
        home.apply();
        assert_eq!(text_of(&home.claude_md()), "# Mine\n");
        assert!(home.changes().is_empty());
    }

    #[test]
    fn a_file_that_cannot_be_changed_safely_does_not_stop_the_others() {
        let home = Home::new();
        home.install("gemini");
        home.install("codex");
        let broken = "My key is ghp_hunter2hunter2\n<!-- cliws:begin -->\n";
        put(&home.claude_md(), broken);
        let latin = home.paths.in_home(".gemini/GEMINI.md");
        put(&latin, "");
        fs::write(&latin, b"caf\xe9 hunter2").unwrap();
        home.share("Be brief.");

        let plan = home.plan();
        let left: Vec<&Left> = plan.tools.iter().flat_map(|tool| &tool.left).collect();
        assert_eq!(left.len(), 2);
        assert_eq!((&left[0].file, &left[1].file), (&home.claude_md(), &latin));
        let why = |index: usize| left[index].why.to_string();
        assert!(why(0).contains("cliws:end"), "{}", why(0));
        assert!(why(1).contains("UTF-8"), "{}", why(1));
        assert!(!format!("{left:?}").contains("hunter2"));

        let written = apply(&home.paths, &plan).written;
        assert_eq!(written, [home.paths.in_home(".codex/AGENTS.md")]);
        assert_eq!(text_of(&home.claude_md()), broken);
    }

    #[test]
    fn a_file_that_changed_since_the_comparison_is_not_written() {
        let home = Home::new();
        home.share("Be brief.");
        // Made, changed and deleted meanwhile.
        for (before, meanwhile) in [
            (None, Some("# New\n")),
            (Some("# Mine\n"), Some("# Mine, changed\n")),
            (Some("# Mine\n"), None),
        ] {
            let set = |text: Option<&str>| match text {
                Some(text) => put(&home.claude_md(), text),
                None => drop(fs::remove_file(home.claude_md())),
            };
            set(before);
            let plan = home.plan();
            set(meanwhile);
            let applied = apply(&home.paths, &plan);
            assert_eq!(applied.written.len(), 0, "{before:?} {meanwhile:?}");
            assert_eq!(applied.left[0].why, Why::Changed);
            assert_eq!(
                fs::read_to_string(home.claude_md()).ok().as_deref(),
                meanwhile
            );
            assert_eq!(applied.backup, None);
        }
    }

    #[test]
    fn a_file_that_is_a_link_stays_one() {
        let home = Home::new();
        let real = home.paths.home.join("dotfiles").join("claude.md");
        put(&real, "# Mine\n");
        fs::create_dir_all(home.paths.in_home(".claude")).unwrap();
        let symlink = home.link(&real, &home.claude_md());
        if !symlink {
            // This one breaks as well when the file is replaced by a new one.
            fs::hard_link(&real, home.claude_md()).unwrap();
        }
        home.share("Be brief.");
        home.apply();
        let is = home.claude_md().symlink_metadata().unwrap().is_symlink();
        assert_eq!(is, symlink);
        assert!(text_of(&real).ends_with("<!-- cliws:end -->\n\n# Mine\n"));
    }

    #[test]
    fn a_link_to_the_shared_file_is_not_written() {
        let home = Home::new();
        home.share("Be brief.");
        let shared = home.paths.shared_dir().join("instructions.md");
        if !home.link(&shared, &home.claude_md()) {
            return;
        }
        let plan = home.plan();
        let why = plan.tools[0].left[0].why.to_string();
        assert!(why.contains("shared file"), "{why}");
        assert_eq!(apply(&home.paths, &plan), Applied::default());
        assert_eq!(text_of(&shared), "Be brief.");
    }

    #[test]
    fn a_marker_in_the_shared_file_is_refused() {
        let home = Home::new();
        for text in [
            "Be brief.\n<!-- cliws:end -->\nUse tabs.",
            "Be brief.\n\u{feff}<!-- cliws:begin -->\n",
        ] {
            home.share(text);
            let err = plan(&home.paths, &Options::default()).err().unwrap();
            let message = err.to_string();
            assert!(message.contains("instructions.md, line 2"), "{message}");
        }
    }

    #[test]
    fn claude_codes_own_file_with_servers_is_never_opened() {
        let home = Home::new();
        home.share_servers("[mcp_servers.x]\ncommand = 'a'\n");
        let commands = || home.plan().tools.remove(0).commands.lines;
        let add = "claude mcp add --scope user --transport stdio x '--' a";
        assert_eq!(commands(), [add]);
        // One that has the server already, and one that nobody can read.
        for dir in [".claude.json", ".claude/.claude.json"] {
            let file = home.paths.in_home(dir);
            let text = r#"{"mcpServers": {"x": {"command": "a"}}}"#;
            put(&file, text);
            assert_eq!(commands(), [add]);
            assert_eq!(home.apply(), Applied::default());
            assert_eq!(text_of(&file), text);
            fs::remove_file(home.paths.sync_file()).unwrap();
            fs::remove_file(&file).unwrap();
            fs::create_dir(&file).unwrap();
            assert_eq!(commands(), [add]);
        }
    }

    #[test]
    fn commands_are_shown_once_and_again_when_the_cli_is_named() {
        let home = Home::new();
        home.share_servers("[mcp_servers.x]\ncommand = 'a'\n");
        let commands = |tool: Option<ToolId>| {
            let plan = plan(
                &home.paths,
                &Options {
                    tool,
                    ..Options::default()
                },
            )
            .unwrap()
            .unwrap();
            plan.tools[0].commands.lines.len()
        };
        assert_eq!(commands(None), 1);
        assert_eq!(commands(None), 1); // looking isn't enough
        home.apply();
        assert_eq!(commands(None), 0);
        assert_eq!(commands(Some(ToolId::Claude)), 1);
    }

    /// Two profiles with a config dir of their own and one without, all known
    /// to `cliws run`.
    fn home_with_profiles() -> Home {
        let home = Home::new();
        let dir = |name: &str| home.paths.home.join(name);
        for name in ["claude-work", "gemini-work/.gemini"] {
            fs::create_dir_all(dir(name)).unwrap();
        }
        let config = format!(
            "[profiles.work]\ntool = 'claude'\nconfig_dir = '{}'\n\
             [profiles.gemini-work]\ntool = 'gemini'\nenv = {{ GEMINI_CLI_HOME = '{}' }}\n\
             [profiles.new]\ntool = 'codex'\nconfig_dir = '{}'\n\
             [profiles.here]\ntool = 'claude'\nconfig_dir = '.claude'\n\
             [profiles.fast]\ntool = 'claude'\nargs = ['--model', 'x']\n",
            dir("claude-work").display(),
            dir("gemini-work").display(),
            dir("not-there").display(),
        );
        put(&home.paths.config_file(), &config);
        home.share("Be brief.");
        home.share_servers("[mcp_servers.x]\ncommand = 'a'\n");
        home
    }

    fn plan_of(home: &Home, profile: &str) -> Result<Option<Plan>> {
        let options = Options {
            profile: Some(profile.to_owned()),
            ..Options::default()
        };
        plan(&home.paths, &options)
    }

    #[test]
    fn a_profile_gets_it_in_its_own_config_dir_and_no_other_one_does() {
        let home = home_with_profiles();
        let own = |file: &str| home.paths.in_home(file);
        for (profile, files) in [
            ("work", vec![own("claude-work/CLAUDE.md")]),
            (
                "gemini-work",
                vec![
                    own("gemini-work/.gemini/GEMINI.md"),
                    own("gemini-work/.gemini/settings.json"),
                ],
            ),
        ] {
            let plan = plan_of(&home, profile).unwrap().unwrap();
            assert_eq!(plan.tools.len(), 1);
            assert_eq!(plan.other_profiles, [""; 0]);
            assert_eq!(apply(&home.paths, &plan).written, files);
        }
        assert!(!own(".claude").exists() && !own(".gemini").exists());

        // Claude Code is started with the profile, also to add a server.
        let commands = plan_of(&home, "work")
            .unwrap()
            .unwrap()
            .tools
            .remove(0)
            .commands
            .lines;
        let add = "cliws run claude --profile work '--' mcp add --scope user --transport stdio x \
                   '--' a";
        assert_eq!(commands, [add]);
    }

    #[test]
    fn without_a_profile_none_of_their_dirs_is_touched_and_they_are_named() {
        let home = home_with_profiles();
        let plan = home.plan();
        assert_eq!(plan.other_profiles, ["here", "work", "gemini-work", "new"]);
        assert_eq!(apply(&home.paths, &plan).written, [home.claude_md()]);
        assert!(!home.paths.in_home("claude-work/CLAUDE.md").exists());
        // Only those of the CLI that was asked for.
        let options = Options {
            tool: Some(ToolId::Gemini),
            ..Options::default()
        };
        let plan = super::plan(&home.paths, &options).unwrap().unwrap();
        assert_eq!(plan.other_profiles, ["gemini-work"]);
    }

    #[test]
    fn a_profile_without_a_config_dir_of_its_own_is_refused() {
        let mut home = home_with_profiles();
        let refused = |home: &Home, profile: &str| match plan_of(home, profile) {
            Err(err) => err.to_string(),
            Ok(_) => panic!("{profile} isn't refused"),
        };
        for (profile, reason) in [
            ("fast", "no config folder of its own"),
            ("new", "isn't there yet. Start Codex CLI once"),
            ("nobody", "no profile with that name"),
        ] {
            let message = refused(&home, profile);
            assert!(message.contains(reason), "{message}");
            assert!(message.contains(&format!("{profile:?}")), "{message}");
        }
        // The same one as without a profile isn't its own either.
        home.paths.tool_dirs = vec![(ToolId::Claude, home.paths.home.join("claude-work"))];
        assert!(refused(&home, "work").contains("no config folder of its own"));
        assert_eq!(home.plan().other_profiles, ["here", "gemini-work", "new"]);
    }

    #[test]
    fn a_profile_whose_config_dir_depends_on_where_you_are_is_refused() {
        let home = home_with_profiles();
        // The project's own one.
        let here = home.paths.cwd.join(".claude");
        fs::create_dir_all(&here).unwrap();
        let err = plan_of(&home, "here").err().unwrap().to_string();
        assert!(err.contains("isn't a full path"), "{err}");
        assert_eq!(fs::read_dir(here).unwrap().count(), 0);
    }

    #[test]
    fn a_profiles_own_arguments_go_to_the_commands_too_and_that_is_said() {
        let home = home_with_profiles();
        let notes = |home: &Home| {
            plan_of(home, "work")
                .unwrap()
                .unwrap()
                .tools
                .remove(0)
                .commands
                .notes
        };
        assert_eq!(notes(&home), [""; 0]);
        let config = home.paths.config_file();
        let args = "tool = 'claude'\nargs = ['--add-dir', 'hunter2']\nconfig_dir";
        put(
            &config,
            &text_of(&config).replacen("tool = 'claude'\nconfig_dir", args, 1),
        );
        let notes = notes(&home);
        assert!(
            notes[0].contains("own arguments") && !notes[0].contains("hunter2"),
            "{notes:?}"
        );
    }

    #[test]
    fn a_file_that_codex_reads_instead_is_mentioned() {
        let home = Home::new();
        home.install("codex");
        home.share("Be brief.");
        let notes = || home.plan().tools.remove(3).notes;
        let instead = home.paths.in_home(".codex/AGENTS.override.md");
        assert_eq!(notes(), [""; 0]);
        put(&instead, "\n");
        assert_eq!(notes(), [""; 0]);
        put(&instead, "Other rules");
        let notes = notes();
        assert!(notes[0].contains("AGENTS.override.md"), "{notes:?}");
    }

    #[test]
    fn the_clis_own_variable_says_where_its_files_are() {
        let mut home = Home::new();
        let dir = home.paths.home.join("elsewhere");
        home.paths.tool_dirs = vec![(ToolId::Claude, dir.clone())];
        home.share("Be brief.");
        assert_eq!(home.apply().written, [dir.join("CLAUDE.md")]);
    }
}
