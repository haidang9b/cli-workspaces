//! `cliws folder ...`: folders that group workspaces, such as `work` or
//! `work/clients`.
//!
//! Folders live only in `config.toml`, like bookmark folders: they have nothing
//! to do with folders on disk. A workspace names the folder it's in
//! (`folder = "work/clients"`), and `[folders."work/clients"]` holds the
//! folder's own settings (its color). Every folder a workspace names exists,
//! with all the folders above it. Removing a folder never removes a workspace:
//! what was inside moves up one level.

use std::collections::{BTreeMap, BTreeSet};

use anyhow::{Result, ensure};
use unicode_width::UnicodeWidthStr;

use crate::color::Rgb;
use crate::config::{
    self, Appearance, Config, ConfigFile, Folder, folder_contains, folder_name, folder_parent,
    normalize_folder_path,
};
use crate::paths::Paths;
use crate::state::State;
use crate::term;

/// One row of the workspace tree, in the order it's shown.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TreeRow {
    Folder { path: String, depth: usize },
    Workspace { name: String, depth: usize },
}

impl TreeRow {
    pub fn depth(&self) -> usize {
        match self {
            Self::Folder { depth, .. } | Self::Workspace { depth, .. } => *depth,
        }
    }
}

/// Folders and workspaces in the order the sidebars and `ws list` show them.
/// At each level: the folders first, by name (ignoring case), then the
/// workspaces in it, most recently used first. The contents of `collapsed`
/// folders are left out. Without folders this is the plain recent list.
pub fn tree(config: &Config, state: &State, collapsed: &BTreeSet<String>) -> Vec<TreeRow> {
    let folders = config.folder_paths();
    let mut rows = Vec::new();
    add_level(config, state, collapsed, &folders, None, 0, &mut rows);
    rows
}

fn add_level(
    config: &Config,
    state: &State,
    collapsed: &BTreeSet<String>,
    folders: &BTreeSet<String>,
    parent: Option<&str>,
    depth: usize,
    rows: &mut Vec<TreeRow>,
) {
    let mut children: Vec<&String> = folders
        .iter()
        .filter(|path| folder_parent(path) == parent)
        .collect();
    children.sort_by_cached_key(|path| (folder_name(path).to_lowercase(), (*path).clone()));
    for path in children {
        rows.push(TreeRow::Folder {
            path: path.clone(),
            depth,
        });
        if !collapsed.contains(path.as_str()) {
            add_level(
                config,
                state,
                collapsed,
                folders,
                Some(path),
                depth + 1,
                rows,
            );
        }
    }
    let here = config
        .workspaces
        .iter()
        .filter(|(_, ws)| ws.folder.as_deref() == parent)
        .map(|(name, _)| name.as_str());
    for name in state.most_recent_first(here) {
        rows.push(TreeRow::Workspace {
            name: name.to_owned(),
            depth,
        });
    }
}

/// How many workspaces each folder holds, counting the folders inside it.
pub fn counts(config: &Config) -> BTreeMap<String, usize> {
    let mut counts: BTreeMap<String, usize> = config
        .folder_paths()
        .into_iter()
        .map(|path| (path, 0))
        .collect();
    for ws in config.workspaces.values() {
        if let Some(folder) = &ws.folder {
            for path in config::folder_and_ancestors(folder) {
                *counts.entry(path.to_owned()).or_default() += 1;
            }
        }
    }
    counts
}

/// Create a folder (and the ones above it) from a path as typed. Returns the
/// path as saved.
pub fn create(paths: &Paths, path: &str, color: Option<String>) -> Result<String> {
    let path = normalize_folder_path(path)?;
    let config = Config::load(&paths.config_file())?;
    ensure!(
        !config.has_folder(&path),
        "folder {path:?} already exists; change it with `cliws folder set {path} ...`"
    );
    let mut file = ConfigFile::open(&paths.config_file())?;
    file.ensure_folder(&path)?;
    file.set_folder(&path, &Folder { color })?;
    file.save()?;
    Ok(path)
}

/// Set or clear (`None`) a folder's own color.
pub fn set_color(paths: &Paths, path: &str, color: Option<String>) -> Result<()> {
    let path = existing(paths, path)?;
    let mut file = ConfigFile::open(&paths.config_file())?;
    file.ensure_folder(&path)?;
    file.set_folder(&path, &Folder { color })?;
    file.save()
}

/// Rename or move a folder with everything in it: `work/clients` to
/// `clients` or `learning/clients`. Returns the new path as saved.
pub fn rename(paths: &Paths, old: &str, new: &str) -> Result<String> {
    let old = existing(paths, old)?;
    let new = normalize_folder_path(new)?;
    if new == old {
        return Ok(new);
    }
    ensure!(
        !folder_contains(&old, &new),
        "can't move folder {old:?} into itself"
    );
    let config = Config::load(&paths.config_file())?;
    ensure!(
        !config.has_folder(&new),
        "a folder named {new:?} already exists"
    );
    let moved = |path: &str| -> String { format!("{new}{}", &path[old.len()..]) };
    let mut file = ConfigFile::open(&paths.config_file())?;
    for path in config
        .folders
        .keys()
        .filter(|path| folder_contains(&old, path))
    {
        file.move_folder(path, &moved(path))?;
    }
    file.ensure_folder(&new)?;
    for (name, ws) in &config.workspaces {
        if let Some(folder) = ws.folder.as_deref().filter(|f| folder_contains(&old, f)) {
            let mut ws = ws.clone();
            ws.folder = Some(moved(folder));
            file.set_workspace(name, &ws)?;
        }
    }
    file.save()?;
    Ok(new)
}

/// What [`remove`] did.
#[derive(Debug, PartialEq, Eq)]
pub struct Removed {
    /// Workspaces that moved up one level.
    pub workspaces: usize,
    /// Folders that moved up one level.
    pub folders: usize,
    /// Where they went: the parent folder, or `None` for the top level.
    pub into: Option<String>,
}

/// Remove a folder. Its workspaces and folders move up one level; nothing
/// else is removed.
pub fn remove(paths: &Paths, path: &str) -> Result<Removed> {
    let path = existing(paths, path)?;
    let parent = folder_parent(&path).map(str::to_owned);
    let config = Config::load(&paths.config_file())?;
    // `work/clients/acme` -> `work/acme` when removing `work/clients`.
    let moved_up = |inner: &str| -> String {
        let rest = &inner[path.len() + 1..];
        match &parent {
            Some(parent) => format!("{parent}/{rest}"),
            None => rest.to_owned(),
        }
    };
    let mut file = ConfigFile::open(&paths.config_file())?;
    file.remove_folder(&path);
    let mut folders = 0;
    for inner in config.folder_paths() {
        if inner != path && folder_contains(&path, &inner) {
            if folder_parent(&inner) == Some(path.as_str()) {
                folders += 1;
            }
            file.move_folder(&inner, &moved_up(&inner))?;
        }
    }
    let mut workspaces = 0;
    for (name, ws) in &config.workspaces {
        let Some(folder) = ws.folder.as_deref().filter(|f| folder_contains(&path, f)) else {
            continue;
        };
        let mut ws = ws.clone();
        ws.folder = if folder == path {
            workspaces += 1;
            parent.clone()
        } else {
            Some(moved_up(folder))
        };
        file.set_workspace(name, &ws)?;
    }
    file.save()?;
    Ok(Removed {
        workspaces,
        folders,
        into: parent,
    })
}

/// Set or clear (`None`) the color of folders that don't have their own.
pub fn set_default_color(paths: &Paths, color: Option<String>) -> Result<()> {
    let config = Config::load(&paths.config_file())?;
    let appearance = Appearance {
        folder_color: color,
        ..config.appearance
    };
    save_appearance(paths, &appearance)
}

/// Replace the `[appearance]` settings. Shared with the desktop window.
pub fn save_appearance(paths: &Paths, appearance: &Appearance) -> Result<()> {
    let mut file = ConfigFile::open(&paths.config_file())?;
    file.set_appearance(appearance)?;
    file.save()
}

/// The saved form of `path`, which must be an existing folder.
fn existing(paths: &Paths, path: &str) -> Result<String> {
    let path = normalize_folder_path(path)?;
    let config = Config::load(&paths.config_file())?;
    ensure!(
        config.has_folder(&path),
        "no folder named {path:?}; see `cliws folder list`"
    );
    Ok(path)
}

/// `name/`, bold and in the folder's color, for plain command output.
pub fn painted(name: &str, rgb: Option<Rgb>, on: bool) -> String {
    let text = term::paint(&format!("{name}/"), rgb, on);
    if on {
        format!("\x1b[1m{text}\x1b[0m")
    } else {
        text
    }
}

// ---------------------------------------------------------------------------
// `cliws folder ...`

pub fn list(paths: &Paths) -> Result<()> {
    let config = Config::load(&paths.config_file())?;
    let on = term::color_enabled();
    let counts = counts(&config);
    let folders: Vec<(String, usize)> = tree(&config, &State::default(), &BTreeSet::new())
        .into_iter()
        .filter_map(|row| match row {
            TreeRow::Folder { path, depth } => Some((path, depth)),
            TreeRow::Workspace { .. } => None,
        })
        .collect();
    if folders.is_empty() {
        println!(
            "No folders yet. Make one with `cliws folder add work`, or put a workspace in one \
             with `cliws ws set <name> --folder work`."
        );
    }
    // Pad by screen cells: names can hold wide characters.
    let shown =
        |(path, depth): &(String, usize)| format!("{}{}/", "  ".repeat(*depth), folder_name(path));
    let name_w = folders.iter().map(|f| shown(f).width()).max().unwrap_or(0);
    let count_text = |path: &str| match counts.get(path).copied().unwrap_or(0) {
        1 => "1 workspace".to_owned(),
        n => format!("{n} workspaces"),
    };
    let count_w = folders
        .iter()
        .map(|(path, _)| count_text(path).width())
        .max()
        .unwrap_or(0);
    for folder in &folders {
        let (path, depth) = folder;
        let own = config
            .folders
            .get(path)
            .and_then(|f| f.color.clone())
            .unwrap_or_default();
        let line = format!(
            "{}{}{}  {:count_w$}  {own}",
            "  ".repeat(*depth),
            painted(folder_name(path), config.folder_rgb(path), on),
            " ".repeat(name_w - shown(folder).width()),
            count_text(path),
        );
        println!("{}", line.trim_end());
    }
    match &config.appearance.folder_color {
        Some(color) => println!(
            "\nFolders without a color of their own (or a parent's) are {color}. \
             Change it with `cliws folder default-color <COLOR>`."
        ),
        None if !folders.is_empty() => println!(
            "\nGive folders without a color one with `cliws folder default-color <COLOR>`."
        ),
        None => {}
    }
    Ok(())
}

pub fn add(paths: &Paths, path: &str, color: Option<String>) -> Result<()> {
    let path = create(paths, path, color)?;
    println!(
        "Created folder {path}/. Put a workspace in it with `cliws ws set <name> --folder {path}`."
    );
    Ok(())
}

pub fn set(paths: &Paths, path: &str, color: Option<String>, clear_color: bool) -> Result<()> {
    ensure!(
        color.is_some() || clear_color,
        "nothing to change: give --color <COLOR> or --no-color"
    );
    set_color(paths, path, color.filter(|_| !clear_color))?;
    println!("Updated folder {}/.", normalize_folder_path(path)?);
    Ok(())
}

pub fn rename_cmd(paths: &Paths, old: &str, new: &str) -> Result<()> {
    let new = rename(paths, old, new)?;
    println!(
        "Moved folder {}/ to {new}/, with everything in it.",
        normalize_folder_path(old)?
    );
    Ok(())
}

pub fn remove_cmd(paths: &Paths, path: &str) -> Result<()> {
    let removed = remove(paths, path)?;
    let into = removed
        .into
        .as_deref()
        .map_or_else(|| "the top level".to_owned(), |parent| format!("{parent}/"));
    let mut moved = Vec::new();
    if removed.workspaces > 0 {
        moved.push(match removed.workspaces {
            1 => "1 workspace".to_owned(),
            n => format!("{n} workspaces"),
        });
    }
    if removed.folders > 0 {
        moved.push(match removed.folders {
            1 => "1 folder".to_owned(),
            n => format!("{n} folders"),
        });
    }
    let path = normalize_folder_path(path)?;
    if moved.is_empty() {
        println!("Removed folder {path}/.");
    } else {
        println!(
            "Removed folder {path}/. Its {} moved to {into}; no workspace was removed.",
            moved.join(" and ")
        );
    }
    Ok(())
}

pub fn default_color(paths: &Paths, color: Option<String>, clear: bool) -> Result<()> {
    if color.is_none() && !clear {
        let config = Config::load(&paths.config_file())?;
        match &config.appearance.folder_color {
            Some(color) => println!("{color}"),
            None => println!("(none: folders without a color use the normal text color)"),
        }
        return Ok(());
    }
    set_default_color(paths, color.filter(|_| !clear))?;
    let config = Config::load(&paths.config_file())?;
    match &config.appearance.folder_color {
        Some(color) => println!("Folders without a color of their own are now {color}."),
        None => println!("Folders without a color of their own now use the normal text color."),
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::Path;

    use super::*;
    use crate::config::Workspace;
    use crate::workspaces::{self, SetOptions, WorkspaceOptions};

    fn setup() -> (tempfile::TempDir, Paths) {
        let tmp = tempfile::tempdir().unwrap();
        let paths = Paths::under(tmp.path());
        fs::create_dir_all(&paths.cwd).unwrap();
        (tmp, paths)
    }

    fn add_ws(paths: &Paths, name: &str, folder: Option<&str>) {
        workspaces::create(
            paths,
            name,
            WorkspaceOptions {
                folder: folder.map(str::to_owned),
                ..WorkspaceOptions::default()
            },
        )
        .unwrap();
    }

    fn load(paths: &Paths) -> Config {
        Config::load(&paths.config_file()).unwrap()
    }

    fn folder_of(paths: &Paths, name: &str) -> Option<String> {
        load(paths).workspaces[name].folder.clone()
    }

    fn rows(config: &Config, collapsed: &[&str]) -> Vec<String> {
        let collapsed = collapsed.iter().map(|s| (*s).to_owned()).collect();
        tree(config, &State::default(), &collapsed)
            .into_iter()
            .map(|row| match row {
                TreeRow::Folder { path, depth } => format!("{}{}/", "  ".repeat(depth), path),
                TreeRow::Workspace { name, depth } => format!("{}{name}", "  ".repeat(depth)),
            })
            .collect()
    }

    #[test]
    fn tree_puts_folders_first_and_nests_them() {
        let mut config = Config::default();
        let ws = |folder: Option<&str>| Workspace {
            folder: folder.map(str::to_owned),
            ..Workspace::new(Path::new("/x").to_path_buf())
        };
        config.workspaces.insert("loose".into(), ws(None));
        config.workspaces.insert("ws1".into(), ws(Some("work")));
        config
            .workspaces
            .insert("ws3".into(), ws(Some("work/clients")));
        config.workspaces.insert("ws4".into(), ws(Some("Learning")));
        config.folders.insert("empty".into(), Folder::default());

        assert_eq!(
            rows(&config, &[]),
            [
                "empty/",
                "Learning/",
                "  ws4",
                "work/",
                "  work/clients/",
                "    ws3",
                "  ws1",
                "loose",
            ]
        );
        assert_eq!(
            rows(&config, &["work"]),
            ["empty/", "Learning/", "  ws4", "work/", "loose"]
        );
        let counts = counts(&config);
        assert_eq!(counts["work"], 2);
        assert_eq!(counts["work/clients"], 1);
        assert_eq!(counts["empty"], 0);
    }

    #[test]
    fn paths_are_normalized_and_checked() {
        assert_eq!(
            normalize_folder_path(" work / clients/").unwrap(),
            "work/clients"
        );
        assert_eq!(
            normalize_folder_path("work\\clients").unwrap(),
            "work/clients"
        );
        assert_eq!(
            normalize_folder_path("Side projects").unwrap(),
            "Side projects"
        );
        assert!(normalize_folder_path("").is_err());
        assert!(normalize_folder_path("/ /").is_err());
        assert!(normalize_folder_path("work/..").is_err());
        assert!(normalize_folder_path(&"x".repeat(41)).is_err());
        assert!(normalize_folder_path(&["a"; 9].join("/")).is_err());
        assert!(normalize_folder_path("bad\u{7}name").is_err());
    }

    #[test]
    fn workspaces_in_folders_keep_their_folders_and_parents() {
        let (_tmp, paths) = setup();
        add_ws(&paths, "api", Some("work / clients"));
        let config = load(&paths);
        assert_eq!(
            config.workspaces["api"].folder.as_deref(),
            Some("work/clients")
        );
        // Both levels got an entry, so they stay when they're empty.
        assert!(config.folders.contains_key("work"));
        assert!(config.folders.contains_key("work/clients"));

        workspaces::update(
            &paths,
            "api",
            SetOptions {
                clear_folder: true,
                ..SetOptions::default()
            },
        )
        .unwrap();
        let config = load(&paths);
        assert_eq!(config.workspaces["api"].folder, None);
        assert!(config.has_folder("work/clients"), "empty folder stays");
    }

    #[test]
    fn create_color_and_default_color() {
        let (_tmp, paths) = setup();
        assert_eq!(
            create(&paths, "work/clients", None).unwrap(),
            "work/clients"
        );
        assert!(create(&paths, "work", None).is_err(), "already exists");
        set_color(&paths, "work", Some("blue".into())).unwrap();
        assert!(set_color(&paths, "work", Some("nope".into())).is_err());
        assert!(set_color(&paths, "nowhere", None).is_err());

        let config = load(&paths);
        let blue = crate::color::parse("blue").unwrap();
        assert_eq!(config.folder_rgb("work"), Some(blue));
        assert_eq!(config.folder_rgb("work/clients"), Some(blue), "inherited");

        create(&paths, "learning", None).unwrap();
        assert_eq!(load(&paths).folder_rgb("learning"), None);
        set_default_color(&paths, Some("gray".into())).unwrap();
        let config = load(&paths);
        assert_eq!(
            config.folder_rgb("learning"),
            crate::color::parse("gray").ok()
        );
        assert_eq!(
            config.folder_rgb("work/clients"),
            Some(blue),
            "own color wins"
        );
        set_default_color(&paths, None).unwrap();
        assert_eq!(load(&paths).appearance, Appearance::default());
        assert!(
            !fs::read_to_string(paths.config_file())
                .unwrap()
                .contains("[appearance]"),
            "default settings leave no section behind"
        );
    }

    #[test]
    fn rename_moves_everything_inside() {
        let (_tmp, paths) = setup();
        add_ws(&paths, "ws1", Some("work"));
        add_ws(&paths, "ws3", Some("work/clients/acme"));
        add_ws(&paths, "ws4", Some("learning"));
        set_color(&paths, "work/clients", Some("teal".into())).unwrap();

        assert!(rename(&paths, "work", "work/inner").is_err(), "into itself");
        assert!(rename(&paths, "work", "learning").is_err(), "taken");
        assert!(rename(&paths, "nope", "x").is_err());

        assert_eq!(rename(&paths, "work", "jobs/2026").unwrap(), "jobs/2026");
        assert_eq!(folder_of(&paths, "ws1").as_deref(), Some("jobs/2026"));
        assert_eq!(
            folder_of(&paths, "ws3").as_deref(),
            Some("jobs/2026/clients/acme")
        );
        assert_eq!(folder_of(&paths, "ws4").as_deref(), Some("learning"));
        let config = load(&paths);
        assert!(!config.has_folder("work"));
        assert_eq!(
            config.folders["jobs/2026/clients"].color.as_deref(),
            Some("teal"),
            "settings move along"
        );
    }

    #[test]
    fn remove_moves_contents_up_and_never_removes_workspaces() {
        let (_tmp, paths) = setup();
        add_ws(&paths, "ws1", Some("work"));
        add_ws(&paths, "ws2", Some("work/clients"));
        add_ws(&paths, "ws3", Some("work/clients/acme"));

        let removed = remove(&paths, "work/clients").unwrap();
        assert_eq!(
            removed,
            Removed {
                workspaces: 1,
                folders: 1,
                into: Some("work".into())
            }
        );
        assert_eq!(folder_of(&paths, "ws2").as_deref(), Some("work"));
        assert_eq!(folder_of(&paths, "ws3").as_deref(), Some("work/acme"));

        let removed = remove(&paths, "work").unwrap();
        assert_eq!(removed.into, None);
        assert_eq!(folder_of(&paths, "ws1"), None);
        assert_eq!(folder_of(&paths, "ws3").as_deref(), Some("acme"));
        assert_eq!(load(&paths).workspaces.len(), 3);
        assert!(remove(&paths, "work").is_err());
    }

    #[test]
    fn hand_written_comments_survive_folder_edits() {
        let (_tmp, paths) = setup();
        fs::create_dir_all(paths.config_file().parent().unwrap()).unwrap();
        fs::write(
            paths.config_file(),
            "# my folders\n[folders.work]\n# blue like the logo\ncolor = \"blue\"\n",
        )
        .unwrap();
        rename(&paths, "work", "jobs").unwrap();
        let text = fs::read_to_string(paths.config_file()).unwrap();
        assert!(text.contains("# my folders"), "{text}");
        assert!(
            text.contains("# blue like the logo\ncolor = \"blue\""),
            "{text}"
        );
        assert!(text.contains("[folders.jobs]"), "{text}");
    }
}
