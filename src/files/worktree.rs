//! What a new worktree gets besides what's in git: a copy of the files in the
//! main worktree that the user listed in `.worktreeinclude` and git ignores,
//! such as `.env`. Without them the project doesn't run there.
//!
//! They may hold keys. So nothing here shows, keeps or logs what's in one, and
//! a CLI's login is never copied: [`Root`] says which files those are.

use std::collections::HashMap;
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use serde::Serialize;

use super::{FilesError, Result, Root, io};
use crate::git::Git;

/// Most names given of each kind; the rest is only counted.
const MAX_NAMES: usize = 100;
/// Most files named in a message.
const MAX_PROBLEMS: usize = 8;

/// Copying more than this isn't what most people expect of one click.
const MANY_FILES: usize = 5_000;
const MANY_BYTES: u64 = 200 * 1024 * 1024;

/// Files to tell the user about.
#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize)]
pub struct Names {
    pub count: usize,
    pub first: Vec<String>,
}

impl Names {
    fn push(&mut self, name: String) {
        self.count += 1;
        if self.first.len() < MAX_NAMES {
            self.first.push(name);
        }
    }
}

/// What would be copied into a new worktree. Paths start at the top of the repository.
#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize)]
pub struct ToCopy {
    pub files: Names,
    pub bytes: u64,
    /// So much that the user should say yes to it first.
    pub large: bool,
    /// Left out: they can hold a CLI's login.
    pub logins: Names,
    /// Left out: a link leads to them, out of the repository.
    pub outside: Names,
    /// Left out: not plain files, such as a repository inside this one.
    pub other: Names,
}

/// What a worktree made now would get. `None`: the repository has no `.worktreeinclude`.
pub fn to_copy(root: &Root, git: &Git) -> Result<Option<ToCopy>> {
    let Some((main, listed)) = listed(root, git)? else {
        return Ok(None);
    };
    let mut all = ToCopy::default();
    let mut sorter = Sorter::new(&main);
    for path in listed {
        match sorter.kind(&path) {
            Kind::Plain { bytes, .. } => {
                all.files.push(path);
                all.bytes += bytes;
            }
            Kind::Login => all.logins.push(path),
            Kind::Outside => all.outside.push(path),
            Kind::Other => all.other.push(path),
        }
    }
    all.large = is_large(all.files.count, all.bytes);
    Ok(Some(all))
}

fn is_large(files: usize, bytes: u64) -> bool {
    files > MANY_FILES || bytes > MANY_BYTES
}

/// What became of the copies.
#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize)]
pub struct Copied {
    pub files: usize,
    pub bytes: u64,
    /// Files that were in the new worktree already. They stay as they are.
    pub kept: usize,
    pub failed: usize,
    /// Which files aren't there and why, to show to the user.
    pub problem: Option<String>,
}

/// Copy the files into the new worktree `to`, each to the same place. Which
/// ones is worked out now, not taken from an earlier [`to_copy`]. One that
/// can't be copied doesn't stop the others.
pub fn copy_to_worktree(root: &Root, git: &Git, to: &Path) -> Copied {
    let mut done = Copied::default();
    let (main, listed) = match listed(root, git) {
        Ok(Some(found)) => found,
        Ok(None) => return done,
        Err(err) => {
            let problem = format!("The files in .worktreeinclude weren't copied: {err}");
            done.problem = Some(problem);
            return done;
        }
    };
    let to = root.moved_to(to);
    let mut problems = Vec::new();
    for path in listed {
        // Copying can take minutes, so what was seen before isn't relied on.
        let Kind::Plain { real, .. } = Sorter::new(&main).kind(&path) else {
            continue;
        };
        match copy(&real, &to, &path) {
            Ok(Some(bytes)) => {
                done.files += 1;
                done.bytes += bytes;
            }
            Ok(None) => done.kept += 1,
            Err(err) => {
                let why = err.to_string();
                let named = why.starts_with(&path);
                problems.push(if named { why } else { format!("{path}: {why}") });
            }
        }
    }
    done.failed = problems.len();
    if done.failed > 0 {
        let more = done.failed.saturating_sub(MAX_PROBLEMS);
        problems.truncate(MAX_PROBLEMS);
        if more > 0 {
            problems.push(format!("and {more} more"));
        }
        done.problem = Some(format!("Not copied:\n{}", problems.join("\n")));
    }
    done
}

/// Copy the file `real` to `path` in the new worktree. `None`: there is
/// something already, and it stays.
fn copy(real: &Path, to: &Root, path: &str) -> Result<Option<u64>> {
    let full = to.writable(path)?;
    if full.symlink_metadata().is_ok() {
        return Ok(None);
    }
    if let Some(dir) = full.parent() {
        // Mostly because the branch has a file by that name.
        let failed = |err| FilesError::Refused(format!("{path}: its folder can't be made: {err}"));
        fs::create_dir_all(dir).map_err(failed)?;
    }
    // Made only if nothing is there, also when it came just now. After this
    // the file is ours to fill.
    match fs::File::create_new(&full) {
        Ok(_) => {}
        Err(err) if err.kind() == ErrorKind::AlreadyExists => return Ok(None),
        Err(err) => return Err(io(path)(err)),
    }
    fs::copy(real, &full).map(Some).map_err(|err| {
        // Half a file looks like the real one. If it can't be removed, the
        // message still names it.
        let _ = fs::remove_file(&full);
        io(path)(err)
    })
}

/// What a listed path is.
enum Kind {
    /// To be copied. `real`: where it is, with every link on the way resolved.
    Plain {
        real: PathBuf,
        bytes: u64,
    },
    Login,
    Outside,
    Other,
}

/// Where a directory or a file really is.
struct Place {
    real: PathBuf,
    /// In the main worktree.
    inside: bool,
}

impl Place {
    /// Of `path` in the main worktree. `None`: nowhere.
    fn of(main: &Root, path: &str) -> Option<Self> {
        let real = main.dir().join(path).canonicalize().ok()?;
        let inside = main.resolve(path).is_ok();
        Some(Self { real, inside })
    }
}

/// Tells what listed paths are, seen from the main worktree. It looks at each
/// directory only once: there can be many thousands of files.
struct Sorter<'a> {
    main: &'a Root,
    dirs: HashMap<String, Option<Place>>,
}

impl<'a> Sorter<'a> {
    fn new(main: &'a Root) -> Self {
        Self {
            main,
            dirs: HashMap::new(),
        }
    }

    fn kind(&mut self, path: &str) -> Kind {
        let main = self.main;
        let full = main.dir().join(path);
        let (place, bytes) = match full.symlink_metadata() {
            Ok(data) if data.is_file() => {
                let (dir, name) = path.rsplit_once('/').unwrap_or(("", path));
                let dir = self.dirs.entry(dir.to_owned());
                let dir = dir.or_insert_with_key(|dir| Place::of(main, dir));
                let place = dir.as_ref().map(|dir| Place {
                    real: dir.real.join(name),
                    inside: dir.inside,
                });
                (place, Some(data.len()))
            }
            // A link, or not a file at all.
            _ => {
                let place = Place::of(main, path);
                let data = place.as_ref().and_then(|at| at.real.metadata().ok());
                let file = data.filter(|data| data.is_file());
                (place, file.map(|data| data.len()))
            }
        };
        let real = place.as_ref().map_or(full.as_path(), |place| &place.real);
        if main.login_to_copy(&full, real).is_some() {
            return Kind::Login;
        }
        // Windows drops these from a name: it would open another file.
        let odd = |part: &str| cfg!(windows) && part.ends_with(['.', ' ']);
        // With a `/` at the end it's a repository of its own.
        if path.ends_with('/') || path.split('/').any(odd) {
            return Kind::Other;
        }
        match (place, bytes) {
            (Some(place), _) if !place.inside => Kind::Outside,
            (Some(Place { real, .. }), Some(bytes)) => Kind::Plain { real, bytes },
            _ => Kind::Other,
        }
    }
}

/// The main worktree, and the files in it that the list and git's ignoring agree on.
fn listed(root: &Root, git: &Git) -> Result<Option<(Root, Vec<String>)>> {
    let Some(main) = git.main_worktree()? else {
        return Ok(None);
    };
    let listed = main.listed_for_worktrees()?;
    Ok(listed.map(|listed| (root.repository(&main), listed)))
}

#[cfg(test)]
mod tests {
    use super::super::testing::{Dir, link_dir};
    use super::*;
    use crate::adapters::ToolId;
    use crate::config::Profile;
    use crate::git::testing::Repo;

    /// A repository that ignores what its `.worktreeinclude` lists: `listed`.
    fn repo(listed: &str) -> Option<(Repo, Dir)> {
        let repo = Repo::new()?;
        repo.file(".gitignore", listed);
        repo.file(".worktreeinclude", listed);
        repo.commit("start");
        Some((repo, Dir::new()))
    }

    /// What someone with a tab in `at` is told.
    fn asked(repo: &Repo, dir: &Dir, at: &Path) -> Option<ToCopy> {
        let root = Root::open(at, &dir.paths, &dir.config).unwrap();
        let git = Git::open(&repo.bin, at).unwrap();
        to_copy(&root, &git).unwrap()
    }

    #[test]
    fn a_new_worktree_would_get_the_listed_files_of_the_main_one() {
        let Some((repo, dir)) = repo(".env\nconfig/*.local\n") else {
            return;
        };
        repo.file(".env", "KEY=1\n");
        repo.file("config/web.local", "0123456789");
        repo.file("config/web.json", "{}");
        repo.git(&["worktree", "add", "-q", "../other"]);
        // Its own `.env` isn't the one that counts.
        let other = repo.outside().join("other");
        std::fs::write(other.join(".env"), "KEY=other\n").unwrap();
        for at in [repo.path(), repo.path().join("config"), other] {
            let found = asked(&repo, &dir, &at).unwrap();
            assert_eq!(found.files.first, [".env", "config/web.local"]);
            assert_eq!((found.files.count, found.bytes), (2, 16));
        }

        std::fs::remove_file(repo.path().join(".worktreeinclude")).unwrap();
        assert_eq!(asked(&repo, &dir, &repo.path()), None);
    }

    /// Logins of every CLI, in the ways one can turn up in a repository.
    const LOGINS: [&str; 6] = [
        ".claude/.credentials.json",
        ".claude/.credentials.json.bak",
        ".codex/auth.json",
        // The same place on Windows, whatever the case.
        if cfg!(windows) {
            "app/.CODEX/Auth.JSON"
        } else {
            "app/.codex/auth.json"
        },
        "app/.gemini/oauth_creds.json",
        "home/.copilot/config.json",
    ];

    #[test]
    fn a_login_is_never_among_them() {
        let Some((repo, mut dir)) = repo("*.json\n*.bak\n.env\n") else {
            return;
        };
        for login in LOGINS {
            repo.file(login, "sesame\n");
        }
        repo.file(".claude/settings.local.json", "{}");
        repo.file("app/auth.json", "{}"); // the project's own
        // A profile's directory, written as seen from wherever the CLI starts.
        let mut profile = Profile::new(ToolId::Codex);
        let var = ("CODEX_HOME".to_owned(), "codex-work".to_owned());
        profile.env.extend([var]);
        dir.config.profiles.insert("work".to_owned(), profile);
        for file in ["auth.json", ".env", "settings.json"] {
            repo.file(&format!("app/codex-work/{file}"), "sesame\n");
        }
        repo.file("app/main.rs", "");
        repo.commit("app");
        repo.git(&["worktree", "add", "-q", "../other"]);

        // Also from where it would be another directory, or none at all.
        let other = repo.outside().join("other");
        for at in [repo.path().join("app"), repo.path(), other.join("app")] {
            let found = asked(&repo, &dir, &at).unwrap();
            assert_eq!(
                found.files.first,
                [
                    ".claude/settings.local.json",
                    "app/auth.json",
                    "app/codex-work/settings.json",
                ]
            );
            let mut logins = found.logins.first;
            logins.sort_unstable();
            let mut expected = LOGINS.to_vec();
            expected.extend(["app/codex-work/.env", "app/codex-work/auth.json"]);
            expected.sort_unstable();
            assert_eq!(logins, expected);
            assert_eq!(found.logins.count, 8);
        }
    }

    #[test]
    fn nor_is_one_in_the_home_a_profile_gives_gemini() {
        let Some((repo, mut dir)) = repo("*.json\n.env\n") else {
            return;
        };
        // Gemini CLI makes its `.gemini` in there. The CLI starts anywhere.
        let mut profile = Profile::new(ToolId::Gemini);
        let var = ("GEMINI_CLI_HOME".to_owned(), "gemini-work".to_owned());
        profile.env.extend([var]);
        dir.config.profiles.insert("work".to_owned(), profile);
        for file in ["oauth_creds.json", ".env", "settings.json"] {
            repo.file(&format!("app/gemini-work/.gemini/{file}"), "sesame\n");
        }
        repo.file("app/gemini-work/.env", "KEY=1\n"); // not the CLI's

        let found = asked(&repo, &dir, &repo.path()).unwrap();
        let mut logins = found.logins.first;
        logins.sort_unstable();
        let own = "app/gemini-work/.gemini";
        assert_eq!(
            logins,
            [format!("{own}/.env"), format!("{own}/oauth_creds.json")]
        );
        let mut files = found.files.first;
        files.sort_unstable();
        assert_eq!(
            files,
            [
                "app/gemini-work/.env".to_owned(),
                format!("{own}/settings.json")
            ]
        );
    }

    #[test]
    fn more_than_200_mb_or_5000_files_is_a_lot() {
        let Some((repo, dir)) = repo("*.bin\nmany/\n") else {
            return;
        };
        let found = || asked(&repo, &dir, &repo.path()).unwrap();
        let file = std::fs::File::create(repo.path().join("a.bin")).unwrap();
        // Its size only: nothing is written.
        file.set_len(200 * 1024 * 1024).unwrap();
        assert!(!found().large);
        file.set_len(200 * 1024 * 1024 + 1).unwrap();
        assert!(found().large);

        assert!(!is_large(5_000, 0));
        assert!(is_large(5_001, 0));
        // Not every name is worth showing.
        for i in 0..120 {
            repo.file(&format!("many/{i}"), "");
        }
        let files = found().files;
        assert_eq!((files.count, files.first.len()), (121, 100));
    }

    #[test]
    fn a_directory_above_the_repository_makes_nothing_a_login() {
        let Some((repo, mut dir)) = repo(".env\n") else {
            return;
        };
        repo.file(".env", "KEY=1\n");
        // The repository is in `<temp dir>/repo`, so this names a part of its path.
        let mut profile = Profile::new(ToolId::Codex);
        profile
            .env
            .insert("CODEX_HOME".to_owned(), "repo".to_owned());
        dir.config.profiles.insert("work".to_owned(), profile);
        let found = asked(&repo, &dir, &repo.path()).unwrap();
        assert_eq!((found.files.count, found.logins.count), (1, 0));
    }

    /// A link to a file. Windows lets only some users make one.
    fn link_file(to: &Path, at: &Path) -> bool {
        #[cfg(windows)]
        let made = std::os::windows::fs::symlink_file(to, at);
        #[cfg(unix)]
        let made = std::os::unix::fs::symlink(to, at);
        made.is_ok()
    }

    /// git goes through a junction on Windows, and never through a link elsewhere.
    fn through(link: &str, file: &str) -> String {
        if cfg!(windows) {
            format!("{link}/{file}")
        } else {
            link.to_owned()
        }
    }

    #[test]
    fn a_link_out_of_the_repository_is_left_out() {
        let Some((repo, dir)) = repo("linked\nalias\n*.env\n.codex/\n") else {
            return;
        };
        let outside = repo.outside().join("outside");
        std::fs::create_dir(&outside).unwrap();
        std::fs::write(outside.join("secret.txt"), "sesame\n").unwrap();
        repo.file(".codex/auth.json", "sesame\n");
        repo.file("web.env", "KEY=1\n");
        if !link_dir(&outside, &repo.path().join("linked"))
            || !link_dir(&repo.path().join(".codex"), &repo.path().join("alias"))
        {
            eprintln!("can't make links here; skipping");
            return;
        }
        let files = link_file(&outside.join("secret.txt"), &repo.path().join("out.env"))
            && link_file(&repo.path().join("gone"), &repo.path().join("gone.env"));

        let found = asked(&repo, &dir, &repo.path()).unwrap();
        assert_eq!(found.files.first, ["web.env"]);
        let mut outside = vec![through("linked", "secret.txt")];
        if files {
            outside.push("out.env".to_owned());
        } else {
            eprintln!("can't make links to files here");
        }
        assert_eq!(found.outside.first, outside);
        // Another way to a login is no way around it.
        let mut left_out = [found.logins.first, found.other.first].concat();
        left_out.retain(|path| path != "gone.env");
        let alias = through("alias", "auth.json");
        left_out.sort_unstable();
        assert_eq!(left_out, [".codex/auth.json".to_owned(), alias]);
        assert_eq!(found.logins.count, if cfg!(windows) { 2 } else { 1 });
    }

    #[test]
    fn a_repository_inside_it_is_left_out() {
        let Some((repo, dir)) = repo("vendor/\n") else {
            return;
        };
        repo.file("vendor/list.txt", "x");
        repo.file("vendor/lib/a.txt", "x");
        repo.git(&["init", "-q", "vendor/lib"]);
        let found = asked(&repo, &dir, &repo.path()).unwrap();
        assert_eq!(found.files.first, ["vendor/list.txt"]);
        assert_eq!(found.other.first, ["vendor/lib/"]);
    }

    /// Windows opens the file `a` when asked for `a.` or `a `, so a file that is
    /// really called that would bring another one along, or become another one.
    #[test]
    #[cfg(windows)]
    fn a_name_that_windows_reads_as_another_one_is_left_out() {
        let Some((repo, dir)) = repo("*.env*\n.claude/\n.codex*/\n") else {
            return;
        };
        repo.file("web.env", "KEY=1\n");
        repo.file(".codex/auth.json", "sesame\n");
        for odd in [
            "web.env.",
            "new.env ",
            r".claude\.credentials.json.",
            r".codex.\auth.json",
        ] {
            // Only a path in this form can name them.
            let odd = format!(r"\\?\{}\{odd}", repo.path().display());
            std::fs::create_dir_all(Path::new(&odd).parent().unwrap()).unwrap();
            std::fs::write(&odd, "sesame\n").unwrap();
        }
        let found = asked(&repo, &dir, &repo.path()).unwrap();
        assert_eq!(found.files.first, ["web.env"]);
        assert_eq!(
            found.logins.first,
            [
                ".claude/.credentials.json.",
                ".codex./auth.json",
                ".codex/auth.json",
            ]
        );
        assert_eq!(found.other.first, ["new.env ", "web.env."]);
    }

    /// Make the worktree `../other`, and copy the files into it with a tab in the main one.
    fn copied(repo: &Repo, dir: &Dir, prepare: impl FnOnce(&Path)) -> (PathBuf, Copied) {
        let other = repo.outside().join("other");
        if !other.exists() {
            repo.git(&["worktree", "add", "-q", "../other"]);
        }
        prepare(&other);
        let root = Root::open(&repo.path(), &dir.paths, &dir.config).unwrap();
        let copied = copy_to_worktree(&root, &repo.open(), &other);
        (other, copied)
    }

    fn text(dir: &Path, path: &str) -> Option<String> {
        std::fs::read_to_string(dir.join(path)).ok()
    }

    #[test]
    fn files_are_copied_to_the_same_place_and_none_is_replaced() {
        let Some((repo, dir)) = repo("*.local\n.env\n") else {
            return;
        };
        // Tracked on this branch, whatever .gitignore says.
        repo.git(&["switch", "-q", "-c", "old"]);
        repo.file("config/kept.local", "of the branch\n");
        repo.git(&["add", "-f", "config/kept.local"]);
        repo.git(&["commit", "-q", "-m", "one more"]);
        repo.git(&["switch", "-q", "main"]);
        repo.git(&["worktree", "add", "-q", "../other", "old"]);
        repo.file("config/kept.local", "mine\n");
        repo.file("config/deep down/web.local", "web\n");
        repo.file(".env", "KEY=1\n");

        let (other, copied) = copied(&repo, &dir, |_| {});
        assert_eq!(text(&other, ".env").as_deref(), Some("KEY=1\n"));
        let web = "config/deep down/web.local";
        assert_eq!(text(&other, web).as_deref(), Some("web\n"));
        let kept = text(&other, "config/kept.local");
        assert_eq!(kept.as_deref(), Some("of the branch\n"));
        let expected = Copied {
            files: 2,
            bytes: 10,
            kept: 1,
            ..Copied::default()
        };
        assert_eq!(copied, expected);
        // Copies, not links: each worktree can have its own from here on.
        std::fs::write(other.join(".env"), "KEY=2\n").unwrap();
        assert_eq!(repo.read(".env").as_deref(), Some("KEY=1\n"));
    }

    #[test]
    fn a_login_isnt_copied_and_nothing_from_outside() {
        let Some((repo, dir)) = repo("*.json\n*.bak\nlinked\nalias\n") else {
            return;
        };
        for login in LOGINS {
            repo.file(login, "sesame\n");
        }
        repo.file("app/auth.json", "{}");
        let outside = repo.outside().join("outside");
        std::fs::create_dir(&outside).unwrap();
        std::fs::write(outside.join("secret.txt"), "sesame\n").unwrap();
        for (to, at) in [
            (&outside, "linked"),
            (&repo.path().join(".claude"), "alias"),
        ] {
            if !link_dir(to, &repo.path().join(at)) {
                eprintln!("can't make links here");
            }
        }
        let (other, copied) = copied(&repo, &dir, |_| {});
        assert_eq!((copied.files, copied.failed), (1, 0));
        assert_eq!(copied.problem, None, "the dialog said so already");
        assert!(other.join("app/auth.json").exists());
        for login in LOGINS {
            assert!(!other.join(login).exists(), "{login} was copied");
        }
        assert!(!other.join("linked").exists() && !other.join("alias").exists());
    }

    #[test]
    fn a_copy_never_leaves_the_new_worktree_through_a_link_in_it() {
        let Some((repo, dir)) = repo("*.local\n") else {
            return;
        };
        for i in 0..10 {
            repo.file(&format!("config/web{i}.local"), "KEY=1\n");
        }
        repo.file("web.local", "KEY=2\n");
        let outside = repo.outside().join("outside");
        std::fs::create_dir(&outside).unwrap();
        // As when the branch has a link where the main worktree has a directory.
        let mut linked = true;
        let (other, copied) = copied(&repo, &dir, |other| {
            linked = link_dir(&outside, &other.join("config"));
        });
        if !linked {
            eprintln!("can't make links here; skipping");
            return;
        }
        assert_eq!(std::fs::read_dir(&outside).unwrap().count(), 0);
        assert_eq!(text(&other, "web.local").as_deref(), Some("KEY=2\n"));
        assert_eq!((copied.files, copied.failed), (1, 10));
        let problem = copied.problem.unwrap();
        assert!(problem.contains("config/web0.local leads out"), "{problem}");
        assert!(problem.ends_with("web7.local leads out of this folder\nand 2 more"));
    }

    #[test]
    fn a_file_that_cant_be_copied_is_named_and_the_others_are_there() {
        let Some((repo, dir)) = repo("*.local\n") else {
            return;
        };
        for file in ["a.local", "config/web.local", "locked.local", "z.local"] {
            repo.file(file, "KEY=1\n");
        }
        let locked = repo.path().join("locked.local");
        // Another program has it open for itself alone.
        #[cfg(windows)]
        let hold = {
            use std::os::windows::fs::OpenOptionsExt;
            let mut options = std::fs::OpenOptions::new();
            options.read(true).share_mode(0).open(&locked).unwrap()
        };
        #[cfg(unix)]
        let hold = {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0)).unwrap();
        };
        let (other, copied) = copied(&repo, &dir, |other| {
            // The branch has a file where the main worktree has a directory.
            std::fs::write(other.join("config"), "a file\n").unwrap();
        });
        let readable = std::fs::read(&locked).is_ok(); // root reads everything
        #[allow(clippy::drop_non_drop)]
        drop(hold);
        for there in ["a.local", "z.local"] {
            assert_eq!(text(&other, there).as_deref(), Some("KEY=1\n"));
        }
        assert_eq!(text(&other, "config").as_deref(), Some("a file\n"));
        let problem = copied.problem.unwrap();
        let folder = "config/web.local: its folder can't be made";
        assert!(problem.contains(folder), "{problem}");
        assert!(!problem.contains("KEY"));
        if !readable {
            assert_eq!((copied.files, copied.failed), (2, 2));
            assert!(problem.contains("locked.local: "), "{problem}");
            // Not an empty one either, which would look like the real thing.
            assert!(!other.join("locked.local").exists());
        }
    }

    #[test]
    fn when_the_list_cant_be_read_it_says_that_nothing_was_copied() {
        let Some((repo, dir)) = repo("*.local\n") else {
            return;
        };
        repo.file("web.local", "KEY=1\n");
        let (other, copied) = copied(&repo, &dir, |_| {
            std::fs::write(repo.path().join(".git/index"), "not an index at all").unwrap();
        });
        assert!(!other.join("web.local").exists());
        assert_eq!(copied.files, 0);
        let problem = copied.problem.unwrap();
        assert!(problem.contains(".worktreeinclude"), "{problem}");
        assert!(problem.contains("index file"), "git's reason: {problem}");
    }
}
