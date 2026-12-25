//! Which lines two versions of our part of a file don't share.

use super::Line;

/// Past this many pairs of lines, both versions are shown whole.
const MAX_PAIRS: usize = 4_000_000;

pub(super) fn compare(old: &[&str], new: &[&str]) -> Vec<Line> {
    let start = old.iter().zip(new).take_while(|(a, b)| a == b).count();
    let (old, new) = (&old[start..], &new[start..]);
    let end = old.iter().rev().zip(new.iter().rev());
    let end = end.take_while(|(a, b)| a == b).count();
    let (old, new) = (&old[..old.len() - end], &new[..new.len() - end]);

    let removed = |line: &&str| Line::Removed((*line).to_owned());
    let added = |line: &&str| Line::Added((*line).to_owned());
    if old.len().saturating_mul(new.len()) > MAX_PAIRS {
        return old
            .iter()
            .map(removed)
            .chain(new.iter().map(added))
            .collect();
    }
    // common[i][j]: how many lines old[i..] and new[j..] can keep.
    let mut common = vec![vec![0u32; new.len() + 1]; old.len() + 1];
    for i in (0..old.len()).rev() {
        for j in (0..new.len()).rev() {
            common[i][j] = if old[i] == new[j] {
                common[i + 1][j + 1] + 1
            } else {
                common[i + 1][j].max(common[i][j + 1])
            };
        }
    }
    let (mut i, mut j) = (0, 0);
    let mut lines = Vec::new();
    while i < old.len() && j < new.len() {
        if old[i] == new[j] {
            (i, j) = (i + 1, j + 1);
        } else if common[i + 1][j] >= common[i][j + 1] {
            lines.push(removed(&old[i]));
            i += 1;
        } else {
            lines.push(added(&new[j]));
            j += 1;
        }
    }
    lines.extend(old[i..].iter().map(removed));
    lines.extend(new[j..].iter().map(added));
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_very_long_versions_are_shown_whole() {
        let version = |name: &str| -> String {
            let lines: String = (0..2100).map(|n| format!("{name} {n}\n")).collect();
            format!("first\n{lines}last\n")
        };
        let (old, new) = (version("old"), version("new"));
        let lines = compare(
            &old.lines().collect::<Vec<_>>(),
            &new.lines().collect::<Vec<_>>(),
        );
        assert_eq!(lines.len(), 4200);
        assert_eq!(lines[0], Line::Removed("old 0".to_owned()));
        assert_eq!(lines[4199], Line::Added("new 2099".to_owned()));
    }
}
