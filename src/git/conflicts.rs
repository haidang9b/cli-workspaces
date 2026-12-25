//! Settling conflicts: a whole file, or one conflict in it.
//!
//! "Current" is the side that was checked out, "incoming" the one that is being
//! brought in. git's own words, ours and theirs, swap their meaning in a rebase.

use std::fs;
use std::io::ErrorKind;
use std::path::Path;

use serde::Deserialize;

use super::changes::disk_stamp;
use super::diff::is_inside;
use super::run::{Git, GitError, Result, refuse};

/// Most bytes read of a file with conflicts.
const MAX_BYTES: u64 = 16 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Keep {
    Current,
    Incoming,
    Both,
}

/// One conflict in a file, as line numbers from 0.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Conflict {
    /// `<<<<<<<`
    start: usize,
    /// Where the current version ends: `|||||||` if there is one, else `=======`.
    current_end: usize,
    /// `=======`
    middle: usize,
    /// `>>>>>>>`
    end: usize,
}

impl Git {
    /// Take one side for the whole file, and mark it as resolved.
    pub fn settle_file(&self, path: &str, keep: Keep) -> Result<()> {
        let stages = self.stages(path)?;
        let (stage, side) = match keep {
            Keep::Current => (2, "--ours"),
            Keep::Incoming => (3, "--theirs"),
            Keep::Both => return refuse("one file can't be both; settle its conflicts one by one"),
        };
        let paths = [path.to_owned()];
        if stages.contains(&stage) {
            self.write_paths(&["restore", side, "--worktree"], &paths)?;
        } else {
            // That side deleted it.
            match fs::remove_file(self.root().join(path)) {
                Err(err) if err.kind() != ErrorKind::NotFound => {
                    return Err(GitError::File(format!("couldn't delete {path}"), err));
                }
                _ => {}
            }
        }
        self.stage(&paths)
    }

    /// Settle the conflict whose `<<<<<<<` is on `line` (from 1). `stamp` is the
    /// one the file had when it was shown.
    pub fn settle_conflict(&self, path: &str, line: u32, keep: Keep, stamp: &str) -> Result<()> {
        self.stages(path)?;
        let full = self.root().join(path);
        let changed = || format!("{path} changed since it was shown; look at it again");
        if disk_stamp(&full) != stamp {
            return refuse(changed());
        }
        let bytes = read(&full).map_err(|err| GitError::File(path.to_owned(), err))?;
        let lines = split(&bytes);
        let start = (line as usize).wrapping_sub(1);
        let Some(at) = conflicts_in(&lines)
            .into_iter()
            .find(|one| one.start == start)
        else {
            return refuse(changed());
        };
        let current = &lines[at.start + 1..at.current_end];
        let incoming = &lines[at.middle + 1..at.end];
        let kept: [&[&[u8]]; 2] = match keep {
            Keep::Current => [current, &[]],
            Keep::Incoming => [&[], incoming],
            Keep::Both => [current, incoming],
        };
        let settled = [&lines[..at.start], kept[0], kept[1], &lines[at.end + 1..]].concat();
        fs::write(&full, settled.concat()).map_err(|err| GitError::File(path.to_owned(), err))
    }

    /// Which versions of a file with conflicts there are: 1 the common one, 2
    /// the current one, 3 the incoming one.
    fn stages(&self, path: &str) -> Result<Vec<u8>> {
        if !is_inside(path) {
            return refuse(format!("{path:?} isn't a file of this repository"));
        }
        // `100644 <id> 2\t<path>`
        let output = self.read(&["ls-files", "--unmerged", "-z", "--", path])?;
        let stages: Vec<u8> = output
            .fields()
            .iter()
            .filter_map(|field| field.split_once('\t'))
            .filter(|(_, name)| *name == path)
            .filter_map(|(facts, _)| facts.rsplit(' ').next()?.parse::<u8>().ok())
            .collect();
        if stages.is_empty() {
            return refuse(format!("{path} has no conflicts anymore"));
        }
        Ok(stages)
    }
}

fn read(path: &Path) -> std::io::Result<Vec<u8>> {
    let meta = path.symlink_metadata()?;
    if !meta.is_file() || meta.len() > MAX_BYTES {
        return Err(std::io::Error::other("not a text file that can be edited"));
    }
    fs::read(path)
}

fn split(bytes: &[u8]) -> Vec<&[u8]> {
    bytes.split_inclusive(|byte| *byte == b'\n').collect()
}

/// Whether the file at `path` still has conflict markers.
pub(super) fn has_markers(path: &Path) -> bool {
    read(path).is_ok_and(|bytes| !conflicts_in(&split(&bytes)).is_empty())
}

fn conflicts_in(lines: &[&[u8]]) -> Vec<Conflict> {
    // Seven of them, then a name or nothing.
    let is_marker = |line: &[u8], mark: u8| {
        line.starts_with(&[mark; 7]) && matches!(line.get(7), None | Some(b' ' | b'\r' | b'\n'))
    };
    let mut found = Vec::new();
    let mut start = None;
    let mut base = None;
    let mut middle = None;
    for (at, line) in lines.iter().enumerate() {
        if is_marker(line, b'<') {
            (start, base, middle) = (Some(at), None, None);
        } else if start.is_some() && middle.is_none() && is_marker(line, b'|') {
            base = base.or(Some(at));
        } else if start.is_some() && middle.is_none() && is_marker(line, b'=') {
            middle = Some(at);
        } else if is_marker(line, b'>')
            && let (Some(start), Some(middle)) = (start.take(), middle.take())
        {
            found.push(Conflict {
                start,
                current_end: base.take().unwrap_or(middle),
                middle,
                end: at,
            });
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::super::testing::Repo;
    use super::*;

    /// git joins conflicts that are closer than this.
    const MIDDLE: &str = "a\r\nb\r\nc\r\nd\r\ne\r\n";

    /// a.txt was changed on both sides, gone.txt changed here and deleted there,
    /// back.txt the other way around, and merging has stopped.
    fn stopped() -> Option<Repo> {
        let repo = Repo::new()?;
        repo.file("a.txt", &format!("top\r\n1\r\n{MIDDLE}1\r\nend"));
        repo.file("gone.txt", "1\n");
        repo.file("back.txt", "1\n");
        repo.commit("first");
        repo.git(&["switch", "-q", "-c", "feat"]);
        repo.file("a.txt", &format!("top\r\nin\r\n{MIDDLE}in\r\nend"));
        repo.file("back.txt", "in\n");
        repo.git(&["rm", "-q", "gone.txt"]);
        repo.commit("on feat");
        repo.git(&["switch", "-q", "main"]);
        repo.file("a.txt", &format!("top\r\ncur\r\n{MIDDLE}cur\r\nend"));
        repo.file("gone.txt", "cur\n");
        repo.git(&["rm", "-q", "back.txt"]);
        repo.commit("on main");
        let merge = repo
            .open()
            .merge(&super::super::Target::Branch("feat".into()));
        assert!(merge.unwrap().conflicts);
        Some(repo)
    }

    fn marker_lines(text: &str) -> Vec<u32> {
        (1..)
            .zip(text.lines())
            .filter(|(_, line)| line.starts_with("<<<<<<<"))
            .map(|(n, _)| n)
            .collect()
    }

    fn stamp(repo: &Repo, path: &str) -> String {
        disk_stamp(&repo.path().join(path))
    }

    #[test]
    fn one_conflict_at_a_time_and_nothing_else_changes() {
        let Some(repo) = stopped() else { return };
        let git = repo.open();
        assert_eq!(git.changes().unwrap().unsettled, ["a.txt"]);
        let lines = marker_lines(&repo.read("a.txt").unwrap());
        assert_eq!(lines.len(), 2);
        // The second first: the first one's line stays the same.
        git.settle_conflict("a.txt", lines[1], Keep::Both, &stamp(&repo, "a.txt"))
            .unwrap();
        let old = stamp(&repo, "a.txt");
        git.settle_conflict("a.txt", lines[0], Keep::Incoming, &old)
            .unwrap();
        assert_eq!(
            repo.read("a.txt"),
            Some(format!("top\r\nin\r\n{MIDDLE}cur\r\nin\r\nend"))
        );
        let now = git.changes().unwrap();
        assert_eq!(now.unsettled, [""; 0]);
        assert_eq!(now.conflicted.len(), 3, "marking it as resolved is a click");
        // Nothing left there, and the stamp is an old one.
        for stamp in [stamp(&repo, "a.txt"), old] {
            let again = git.settle_conflict("a.txt", lines[0], Keep::Current, &stamp);
            assert!(again.is_err());
        }
    }

    #[test]
    fn a_file_that_changed_meanwhile_is_left_alone() {
        let Some(repo) = stopped() else { return };
        let git = repo.open();
        let old = stamp(&repo, "a.txt");
        let edited = format!("{}\nedited", repo.read("a.txt").unwrap());
        repo.file("a.txt", &edited);
        let line = marker_lines(&edited)[0];
        let settled = git.settle_conflict("a.txt", line, Keep::Current, &old);
        assert!(settled.unwrap_err().to_string().contains("changed"));
        assert_eq!(repo.read("a.txt"), Some(edited));
        for bad in ["../a.txt", "", "b.txt"] {
            assert!(git.settle_conflict(bad, 1, Keep::Current, "").is_err());
            assert!(git.settle_file(bad, Keep::Current).is_err());
        }
    }

    #[test]
    fn a_whole_file_takes_one_side_even_if_that_side_deleted_it() {
        for (keep, a, gone, back) in [
            (Keep::Current, "cur", Some("cur\n"), None),
            (Keep::Incoming, "in", None, Some("in\n")),
        ] {
            let Some(repo) = stopped() else { return };
            let git = repo.open();
            for path in ["a.txt", "gone.txt", "back.txt"] {
                git.settle_file(path, keep).unwrap();
            }
            assert_eq!(repo.read("a.txt").unwrap().lines().nth(1), Some(a));
            assert_eq!(repo.read("gone.txt").as_deref(), gone, "{keep:?}");
            assert_eq!(repo.read("back.txt").as_deref(), back, "{keep:?}");
            assert!(!git.has_conflicts().unwrap());
            assert!(git.settle_file("a.txt", keep).is_err(), "settled already");
        }
    }

    #[test]
    fn finds_conflicts_with_a_base_and_skips_broken_ones() {
        let text = b"<<<<<<< HEAD\na\n||||||| base\nb\n=======\nc\n>>>>>>> feat\n\
                     <<<<<<< not closed\n<<<<<<< HEAD\n=======\n>>>>>>> x\n<<<<<<<<<< no\n";
        let lines: Vec<&[u8]> = text.split_inclusive(|byte| *byte == b'\n').collect();
        let whole = |start, current_end, middle, end| Conflict {
            start,
            current_end,
            middle,
            end,
        };
        assert_eq!(
            conflicts_in(&lines),
            [whole(0, 2, 4, 6), whole(8, 9, 9, 10)]
        );
    }
}
