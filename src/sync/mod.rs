//! Config sync: the user's shared files, written into each CLI's own files.

mod backup;
mod compare;
mod markdown;
mod secrets;
mod shared;

use std::path::{Path, PathBuf};
use std::{fs, io};

use crate::adapters::{self, ToolId};
use crate::color::Rgb;
use crate::paths::Paths;
use crate::term;

pub use shared::init;

#[derive(Debug, thiserror::Error)]
pub enum SyncError {
    #[error("{}: {source}", path.display())]
    Io { path: PathBuf, source: io::Error },
    #[error(
        "{}: {source}. It may be incomplete now. As it was before, it is in {}",
        path.display(),
        backup.display()
    )]
    HalfWritten {
        path: PathBuf,
        backup: PathBuf,
        source: io::Error,
    },
    #[error("{}: {reason}", path.display())]
    Unusable { path: PathBuf, reason: String },
    /// `shown` is only the start of it.
    #[error(
        "{}, line {line}: {shown:?} looks like a key, token or password, and CLI Workspaces never \
         stores one. Take it out, and name an environment variable instead",
        path.display()
    )]
    Secret {
        path: PathBuf,
        line: usize,
        shown: String,
    },
}

pub type Result<T> = std::result::Result<T, SyncError>;

/// What config sync would do. Nothing is written until [`apply`].
///
/// Not `Debug`, so that it never ends up in a log: it holds all of the user's file.
#[derive(Default)]
pub struct Plan {
    pub changes: Vec<Change>,
}

/// One file of a CLI that isn't as the shared files want it.
pub struct Change {
    pub tool: ToolId,
    pub file: PathBuf,
    /// What is different. Only our own lines: the user's may hold a key.
    pub lines: Vec<Line>,
    is_new: bool,
    after: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Line {
    Added(String),
    Removed(String),
}

#[derive(Debug, Default, PartialEq)]
pub struct Applied {
    pub written: Vec<PathBuf>,
    /// Where the files are as they were before. `None` when all are new.
    pub backup: Option<PathBuf>,
}

/// Compare the shared files with every CLI's own. `None` when the user has no
/// shared file yet.
pub fn plan(paths: &Paths) -> Result<Option<Plan>> {
    let Some(instructions) = shared::instructions(paths)? else {
        return Ok(None);
    };
    let mut plan = Plan::default();
    if instructions.trim().is_empty() {
        return Ok(Some(plan));
    }
    for adapter in adapters::all() {
        let Some(name) = adapter.instructions_file() else {
            continue;
        };
        let file = paths.tool_config_dir(adapter.as_ref()).join(name);
        let before = read(&file)?;
        let text = before.as_deref().unwrap_or("");
        let unusable = |reason: &str| SyncError::Unusable {
            path: file.clone(),
            reason: reason.to_owned(),
        };
        let after = markdown::put(text, &instructions).map_err(unusable)?;
        if after == text {
            continue;
        }
        let old = markdown::shared_lines(text).map_err(unusable)?;
        let new = markdown::shared_lines(&after).map_err(unusable)?;
        plan.changes.push(Change {
            tool: adapter.id(),
            lines: compare::compare(&old, &new)
                .into_iter()
                .map(without_key)
                .collect(),
            is_new: before.is_none(),
            after,
            file,
        });
    }
    Ok(Some(plan))
}

/// Write what `plan` says, each file after a copy of it.
pub fn apply(paths: &Paths, plan: &Plan) -> Result<Applied> {
    // In place, not through a new file, so links and permissions stay.
    apply_with(paths, plan, |file, text| fs::write(file, text))
}

fn apply_with(
    paths: &Paths,
    plan: &Plan,
    write: impl Fn(&Path, &str) -> io::Result<()>,
) -> Result<Applied> {
    let mut backup = backup::Backup::new(paths);
    let mut written = Vec::new();
    for change in &plan.changes {
        let file = &change.file;
        if change.is_new {
            if let Some(dir) = file.parent() {
                fs::create_dir_all(dir).map_err(io_at(dir))?;
            }
            write(file, &change.after).map_err(io_at(file))?;
        } else {
            // One that can't be written needs no backup either.
            let open = fs::OpenOptions::new().write(true).open(file);
            open.map_err(io_at(file))?;
            let copy = backup.copy(change.tool, file)?;
            if let Err(source) = write(file, &change.after) {
                backup.finish();
                return Err(SyncError::HalfWritten {
                    path: file.clone(),
                    backup: copy,
                    source,
                });
            }
        }
        written.push(file.clone());
    }
    let backup = backup.finish();
    tracing::info!(files = written.len(), "config sync wrote");
    Ok(Applied { written, backup })
}

/// What was in our part may have been typed there by the user, a key as well.
fn without_key(line: Line) -> Line {
    match line {
        Line::Removed(text) if secrets::find(&text).is_some() => {
            Line::Removed("(not shown: this line looks like it has a key in it)".to_owned())
        }
        line => line,
    }
}

fn io_at(path: &Path) -> impl FnOnce(io::Error) -> SyncError {
    let path = path.to_owned();
    move |source| SyncError::Io { path, source }
}

/// `cliws sync --init`
pub fn init_cmd(paths: &Paths) -> Result<()> {
    for (file, new) in init(paths)? {
        let file = file.display();
        if new {
            println!("Made {file}");
        } else {
            println!("Already there: {file}");
        }
    }
    println!("Write in it what your CLIs should know in every project, then run `cliws sync`.");
    Ok(())
}

/// `cliws sync`, and with `write` `cliws sync --apply`.
pub fn cmd(paths: &Paths, write: bool) -> Result<()> {
    let Some(plan) = plan(paths)? else {
        println!("There is no shared file yet. `cliws sync --init` makes it.");
        return Ok(());
    };
    // Before any output: that ends the program when nobody reads it anymore.
    let applied = if write {
        Some(apply(paths, &plan)?)
    } else {
        None
    };
    print!("{}", render(&plan, term::color_enabled()));
    if plan.changes.is_empty() {
        println!("Everything is up to date.");
    } else if let Some(applied) = applied {
        println!("Written.");
        if let Some(backup) = applied.backup {
            println!("Backup: {}", backup.display());
        }
    } else {
        println!("Nothing is written yet. `cliws sync --apply` writes it, after a backup.");
    }
    Ok(())
}

fn render(plan: &Plan, color: bool) -> String {
    const GREEN: Rgb = Rgb(0x22, 0xc5, 0x5e);
    const RED: Rgb = Rgb(0xef, 0x44, 0x44);
    let mut out = String::new();
    for change in &plan.changes {
        let name = adapters::get(change.tool).display_name();
        let new = if change.is_new { " (new)" } else { "" };
        out += &format!("{name}: {}{new}\n", change.file.display());
        for line in &change.lines {
            let (sign, text, rgb) = match line {
                Line::Added(text) => ('+', text, GREEN),
                Line::Removed(text) => ('-', text, RED),
            };
            // A control character could do something to the terminal.
            let text = text.replace(|c: char| c.is_control() && c != '\t', "\u{fffd}");
            out += &term::paint(&format!("  {sign} {text}"), Some(rgb), color);
            out.push('\n');
        }
        out.push('\n');
    }
    out
}

/// The text in `file`, or `None` if it isn't there.
fn read(file: &Path) -> Result<Option<String>> {
    let bytes = match fs::read(file) {
        Ok(bytes) => bytes,
        Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(err) => return Err(io_at(file)(err)),
    };
    String::from_utf8(bytes)
        .map(Some)
        .map_err(|_| SyncError::Unusable {
            path: file.to_owned(),
            reason: "it isn't written in UTF-8".to_owned(),
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Home {
        _tmp: tempfile::TempDir,
        paths: Paths,
    }

    impl Home {
        fn new() -> Self {
            let tmp = tempfile::tempdir().unwrap();
            let paths = Paths::under(tmp.path());
            Self { _tmp: tmp, paths }
        }

        fn share(&self, instructions: &str) {
            put(
                &self.paths.shared_dir().join("instructions.md"),
                instructions,
            );
        }

        fn claude_md(&self) -> PathBuf {
            self.paths.in_home(".claude/CLAUDE.md")
        }

        fn plan(&self) -> Plan {
            plan(&self.paths).unwrap().unwrap()
        }

        fn apply(&self) -> Applied {
            apply(&self.paths, &self.plan()).unwrap()
        }

        /// The names in the backups directory, in order.
        fn backups(&self) -> Vec<String> {
            let mut names: Vec<_> = fs::read_dir(self.paths.backups_dir())
                .into_iter()
                .flatten()
                .map(|entry| entry.unwrap().file_name().into_string().unwrap())
                .collect();
            names.sort();
            names
        }
    }

    fn put(file: &Path, text: &str) {
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, text).unwrap();
    }

    fn text_of(file: &Path) -> String {
        fs::read_to_string(file).unwrap()
    }

    fn added(text: &str) -> Line {
        Line::Added(text.to_owned())
    }

    fn removed(text: &str) -> Line {
        Line::Removed(text.to_owned())
    }

    #[test]
    fn without_a_shared_file_there_is_nothing_to_plan() {
        assert!(plan(&Home::new().paths).unwrap().is_none());
    }

    #[test]
    fn a_plan_writes_nothing() {
        let home = Home::new();
        home.share("Be brief.\n");
        assert_eq!(home.plan().changes.len(), 1);
        assert!(!home.paths.home.exists());
        assert!(!home.paths.data_dir.exists());
    }

    #[test]
    fn a_plan_shows_the_lines_that_change_and_none_of_the_users_own() {
        let home = Home::new();
        put(&home.claude_md(), "My key is ghp_hunter2hunter2.\n");
        home.share("Be brief.\nUse tabs.\nTest first.\n");
        let new = home.plan().changes.remove(0);
        assert_eq!((new.tool, &new.file), (ToolId::Claude, &home.claude_md()));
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
            home.plan().changes.remove(0).lines,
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
                backup: None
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
        assert!(apply(&home.paths, &home.plan()).is_err());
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

        assert!(home.plan().changes.is_empty());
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
        assert!(matches!(plan(&home.paths), Err(SyncError::Secret { .. })));
    }

    #[test]
    fn the_output_names_the_cli_and_the_file_and_shows_the_lines() {
        let change = |file: &str, is_new, lines| Change {
            tool: ToolId::Claude,
            file: file.into(),
            lines,
            is_new,
            after: "not shown".to_owned(),
        };
        let plan = Plan {
            changes: vec![
                change("home/.claude/CLAUDE.md", true, vec![added("Be brief.")]),
                change(
                    "work/CLAUDE.md",
                    false,
                    vec![removed("Use\ttabs."), added("\x1b[2JUse spaces.")],
                ),
            ],
        };
        insta::assert_snapshot!(render(&plan, false), @r"
        Claude Code: home/.claude/CLAUDE.md (new)
          + Be brief.

        Claude Code: work/CLAUDE.md
          - Use	tabs.
          + �[2JUse spaces.
        ");
        assert!(render(&plan, true).contains("\x1b[38;2;34;197;94m  + Be brief.\x1b[0m"));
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
            home.plan().changes.remove(0).lines,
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
        let result = apply(&home.paths, &home.plan());
        read_only(false);
        assert!(result.is_err());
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
        let message = apply_with(&home.paths, &home.plan(), full)
            .unwrap_err()
            .to_string();
        let backups = home.backups();
        assert_eq!(backups.len(), 1);
        let backup = home.paths.backups_dir().join(&backups[0]);
        assert!(message.contains("the disk is full"), "{message}");
        assert!(message.contains(&*backup.to_string_lossy()), "{message}");
        assert_eq!(text_of(&backup.join("claude/CLAUDE.md")), "# Mine\n");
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
    fn the_clis_own_variable_says_where_its_files_are() {
        let mut home = Home::new();
        let dir = home.paths.home.join("elsewhere");
        home.paths.tool_dirs = vec![(ToolId::Claude, dir.clone())];
        home.share("Be brief.");
        assert_eq!(home.apply().written, [dir.join("CLAUDE.md")]);
    }
}
