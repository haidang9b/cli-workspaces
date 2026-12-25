//! Staging, unstaging and discarding a part of a file: one block of its
//! changes, or some lines of it.
//!
//! The part is cut out of git's own diff and given to `git apply`, which
//! changes everything or nothing.

use serde::Deserialize;

use super::diff::{Source, diff_key, is_inside, parse_hunk_header};
use super::run::{Git, Result, refuse};

/// Which lines, by where they are in the diff that was shown.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Part {
    /// The [`FileDiff::key`](super::FileDiff) of that diff.
    pub key: String,
    /// Which block, from 0.
    pub hunk: usize,
    /// The first and last line in it, from 0. `None`: all of it.
    pub lines: Option<(usize, usize)>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PartAction {
    Stage,
    Unstage,
    /// Throw it away on disk.
    Discard,
}

impl Git {
    /// Do `action` with a part of the changes in the file at `path`. Nothing
    /// happens if they aren't the ones that were shown.
    pub fn apply_part(&self, path: &str, part: &Part, action: PartAction) -> Result<()> {
        if !is_inside(path) {
            return refuse(format!("{path:?} isn't a file of this repository"));
        }
        let source = match action {
            PartAction::Stage | PartAction::Discard => Source::Unstaged,
            PartAction::Unstage => Source::Staged,
        };
        let raw = self.raw_diff(&source, path, None)?;
        if raw.truncated {
            return refuse(format!("{path} has too many changes to take them apart"));
        }
        if diff_key(&raw) != part.key {
            return refuse(format!(
                "{path} changed since it was shown; look at it again"
            ));
        }
        // Staging goes from the old version to the new one, the others go back.
        let reverse = action != PartAction::Stage;
        let patch = cut(&raw.stdout, part, reverse)?;
        let mut args = vec!["apply", "--whitespace=nowarn"];
        if action != PartAction::Discard {
            args.push("--cached");
        }
        if reverse {
            args.push("--reverse");
        }
        args.push("-");
        self.write(&args, Some(patch)).map(drop)
    }
}

/// The patch for one part of `raw`, the diff of one file.
///
/// What isn't chosen has to look as if nobody had changed it. Going from the old
/// version to the new one, a removed line that isn't chosen is still there, and an
/// added one isn't there yet. Going back it's the other way around.
fn cut(raw: &[u8], part: &Part, reverse: bool) -> Result<Vec<u8>> {
    let whole_only = "only a file that was changed can be taken apart; use the whole file";
    let mut lines = raw.split_inclusive(|byte| *byte == b'\n').peekable();
    let mut patch = Vec::new();
    while let Some(line) = lines.next_if(|line| !line.starts_with(b"@@ -")) {
        if ["new file", "deleted file", "rename ", "copy "]
            .iter()
            .any(|other| line.starts_with(other.as_bytes()))
        {
            return refuse(whole_only);
        }
        // Without the mode: that isn't one of the lines.
        if ["diff --git ", "--- ", "+++ "]
            .iter()
            .any(|kept| line.starts_with(kept.as_bytes()))
        {
            patch.extend_from_slice(line);
        }
    }

    let mut hunk = 0;
    while let Some(header) = lines.next() {
        let text = String::from_utf8_lossy(header);
        let Some((old_start, mut old, new_start, mut new, _)) = parse_hunk_header(&text) else {
            return refuse(whole_only);
        };
        let mut body: Vec<&[u8]> = Vec::new();
        while let Some(line) = lines.next_if(|line| old > 0 || new > 0 || line.starts_with(b"\\")) {
            let mark = line[0];
            if !matches!(mark, b'+' | b'\\') {
                old = old.saturating_sub(1);
            }
            if !matches!(mark, b'-' | b'\\') {
                new = new.saturating_sub(1);
            }
            body.push(line);
        }
        if hunk < part.hunk {
            hunk += 1;
            continue;
        }
        let start = if reverse { new_start } else { old_start };
        patch.extend(cut_hunk(&body, part.lines, start, reverse)?);
        return Ok(patch);
    }
    refuse("these changes aren't there anymore; look at the file again")
}

fn cut_hunk(
    body: &[&[u8]],
    chosen: Option<(usize, usize)>,
    start: u32,
    reverse: bool,
) -> Result<Vec<u8>> {
    let (first, last) = chosen.unwrap_or((0, body.len().saturating_sub(1)));
    if first > last || last >= body.len() {
        return refuse("these lines aren't there anymore; look at the file again");
    }
    let still_there = if reverse { b'+' } else { b'-' };
    let mut text = Vec::new();
    let (mut old, mut new) = (0, 0);
    let mut changes = false;
    // The line before was kept; and which sides have had their very last line.
    let mut kept = false;
    let mut mark = b' ';
    let (mut old_ended, mut new_ended) = (false, false);
    for (at, line) in body.iter().enumerate() {
        if line[0] == b'\\' {
            // About the line before: it has no line break.
            if kept {
                text.extend_from_slice(line);
                old_ended |= mark != b'+';
                new_ended |= mark != b'-';
            }
            continue;
        }
        let is_change = matches!(line[0], b'+' | b'-');
        let is_chosen = (first..=last).contains(&at);
        kept = !is_change || is_chosen || line[0] == still_there;
        if !kept {
            continue;
        }
        mark = if is_change && is_chosen {
            line[0]
        } else {
            b' '
        };
        changes |= mark != b' ';
        // A line after the last one: it would be glued to it.
        if (mark != b'+' && old_ended) || (mark != b'-' && new_ended) {
            return refuse(
                "the last line has no line break, so these lines can't be taken apart; \
                 take the whole block",
            );
        }
        old += u32::from(mark != b'+');
        new += u32::from(mark != b'-');
        if is_change {
            text.push(mark);
            text.extend_from_slice(&line[1..]);
        } else {
            text.extend_from_slice(line);
        }
    }
    if !changes {
        return refuse("nothing changed in these lines");
    }
    let other = start.max(1);
    let (from, to) = if reverse {
        (other, start)
    } else {
        (start, other)
    };
    let mut hunk = format!("@@ -{from},{old} +{to},{new} @@\n").into_bytes();
    hunk.extend(text);
    Ok(hunk)
}

#[cfg(test)]
mod tests {
    use super::super::testing::Repo;
    use super::*;

    const OLD: &str = "1\n2\n3\n4\n5\n6\n7\n8\n9\n10\n11\n12\n";
    /// Two blocks: line 2 changed and one added after it, and line 11 gone.
    const NEW: &str = "1\ntwo\n2.5\n3\n4\n5\n6\n7\n8\n9\n10\n12\n";

    fn changed(old: &str, new: &str) -> Option<Repo> {
        let repo = Repo::new()?;
        repo.file("a b.txt", old);
        repo.commit("first");
        repo.file("a b.txt", new);
        Some(repo)
    }

    fn part(git: &Git, source: &Source, hunk: usize, lines: Option<(usize, usize)>) -> Part {
        let key = git.file_diff(source, "a b.txt", None).unwrap().key;
        Part { key, hunk, lines }
    }

    fn staged(repo: &Repo) -> String {
        repo.git(&["show", ":a b.txt"]) + "\n"
    }

    #[test]
    fn one_block_is_staged_and_unstaged() {
        let Some(repo) = changed(OLD, NEW) else {
            return;
        };
        let git = repo.open();
        let second = part(&git, &Source::Unstaged, 1, None);
        git.apply_part("a b.txt", &second, PartAction::Stage)
            .unwrap();
        assert_eq!(staged(&repo), OLD.replace("11\n", ""));
        assert_eq!(repo.read("a b.txt").as_deref(), Some(NEW));

        let staged_part = part(&git, &Source::Staged, 0, None);
        git.apply_part("a b.txt", &staged_part, PartAction::Unstage)
            .unwrap();
        assert_eq!(staged(&repo), OLD);
        assert_eq!(repo.read("a b.txt").as_deref(), Some(NEW));
    }

    #[test]
    fn some_lines_of_a_block() {
        // The first block is: 1, -2, +two, +2.5, 3, 4, 5.
        for (lines, expected) in [
            ((3, 3), OLD.replace("2\n3\n", "2\n2.5\n3\n")),
            ((1, 2), OLD.replace("1\n2\n", "1\ntwo\n")),
            ((1, 1), OLD.replace("1\n2\n3\n", "1\n3\n")),
        ] {
            let Some(repo) = changed(OLD, NEW) else {
                return;
            };
            let git = repo.open();
            let some = part(&git, &Source::Unstaged, 0, Some(lines));
            git.apply_part("a b.txt", &some, PartAction::Stage).unwrap();
            assert_eq!(staged(&repo), expected, "{lines:?}");
            assert_eq!(repo.read("a b.txt").as_deref(), Some(NEW));
        }
    }

    #[test]
    fn some_lines_are_unstaged_or_discarded() {
        let Some(repo) = changed(OLD, NEW) else {
            return;
        };
        let git = repo.open();
        repo.git(&["add", "-A"]);
        let added = part(&git, &Source::Staged, 0, Some((3, 3)));
        git.apply_part("a b.txt", &added, PartAction::Unstage)
            .unwrap();
        assert_eq!(staged(&repo), NEW.replace("2.5\n", ""));
        assert_eq!(repo.read("a b.txt").as_deref(), Some(NEW));

        // What's left unstaged is that line; throw it away.
        let left = part(&git, &Source::Unstaged, 0, None);
        git.apply_part("a b.txt", &left, PartAction::Discard)
            .unwrap();
        assert_eq!(repo.read("a b.txt"), Some(NEW.replace("2.5\n", "")));
        assert_eq!(staged(&repo), NEW.replace("2.5\n", ""));
    }

    #[test]
    fn line_endings_and_a_missing_last_newline_stay() {
        let old = "a\r\nb\r\nc";
        let new = "a\r\nB\r\nc\r\nd";
        for autocrlf in ["false", "true"] {
            let Some(repo) = Repo::new() else { return };
            repo.git(&["config", "core.autocrlf", autocrlf]);
            repo.file("a b.txt", old);
            repo.commit("first");
            repo.file("a b.txt", new);
            let git = repo.open();
            let all = part(&git, &Source::Unstaged, 0, None);
            git.apply_part("a b.txt", &all, PartAction::Stage).unwrap();
            assert_eq!(git.changes().unwrap().unstaged, [], "autocrlf={autocrlf}");
            repo.git(&["reset", "-q"]);
            git.apply_part("a b.txt", &all, PartAction::Discard)
                .unwrap();
            assert_eq!(repo.read("a b.txt").as_deref(), Some(old), "{autocrlf}");
        }
    }

    #[test]
    fn lines_are_never_glued_to_a_last_line_without_a_break() {
        // The block is: a, -b (no break), +b, +c (no break).
        let Some(repo) = changed("a\nb", "a\nb\nc") else {
            return;
        };
        let git = repo.open();
        let last = part(&git, &Source::Unstaged, 0, Some((4, 4)));
        let done = git.apply_part("a b.txt", &last, PartAction::Stage);
        assert!(done.unwrap_err().to_string().contains("no line break"));
        assert_eq!(staged(&repo), "a\nb\n", "as it was");
        let most = part(&git, &Source::Unstaged, 0, Some((1, 4)));
        git.apply_part("a b.txt", &most, PartAction::Stage).unwrap();
        assert_eq!(staged(&repo), "a\nb\nc\n");
    }

    #[test]
    fn the_same_lines_elsewhere_arent_mixed_up() {
        let block = "{\n  x\n}\n\n";
        let old = block.repeat(12);
        let lines: Vec<&str> = old.lines().collect();
        let mut new: Vec<&str> = lines.clone();
        new.insert(42, "  second");
        new.insert(2, "  first");
        let text = |lines: &[&str]| lines.join("\n") + "\n";
        let Some(repo) = changed(&old, &text(&new)) else {
            return;
        };
        let git = repo.open();
        let second = part(&git, &Source::Unstaged, 1, None);
        git.apply_part("a b.txt", &second, PartAction::Stage)
            .unwrap();
        let mut expected = lines;
        expected.insert(42, "  second");
        assert_eq!(staged(&repo).trim_end(), text(&expected).trim_end());
    }

    #[test]
    fn whoever_changed_the_file_meanwhile_wins() {
        let Some(repo) = changed(OLD, NEW) else {
            return;
        };
        let git = repo.open();
        let shown = part(&git, &Source::Unstaged, 0, None);
        repo.file("a b.txt", &NEW.replace("two", "2!"));
        for action in [PartAction::Stage, PartAction::Discard] {
            let err = git.apply_part("a b.txt", &shown, action).unwrap_err();
            assert!(err.to_string().contains("changed"), "{err}");
        }
        assert_eq!(staged(&repo), OLD);
        assert_eq!(repo.read("a b.txt"), Some(NEW.replace("two", "2!")));

        // Lines that aren't there, or that nothing changed in.
        let mut now = part(&git, &Source::Unstaged, 9, None);
        let refused = |part: &Part| {
            let done = git.apply_part("a b.txt", part, PartAction::Stage);
            assert!(done.is_err(), "{part:?}");
        };
        refused(&now);
        now.hunk = 0;
        for lines in [(0, 0), (3, 1), (90, 99)] {
            now.lines = Some(lines);
            refused(&now);
        }
        // A new file has no part to go back to.
        repo.file("a b.txt", OLD);
        repo.file("new.txt", "x\n");
        repo.git(&["add", "-N", "new.txt"]);
        let key = git
            .file_diff(&Source::Unstaged, "new.txt", None)
            .unwrap()
            .key;
        let whole = Part {
            key,
            hunk: 0,
            lines: None,
        };
        assert!(
            git.apply_part("new.txt", &whole, PartAction::Stage)
                .is_err()
        );
    }
}
