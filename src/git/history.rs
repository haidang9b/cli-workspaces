//! Commits, newest first, with the graph that shows how branches split and join.

use std::hash::{DefaultHasher, Hash, Hasher};

use serde::Serialize;

use super::changes::FileChange;
use super::run::{Git, GitError, Result, refuse};

/// Most commits listed at once.
const MAX_COMMITS: usize = 5000;
/// Between the fields of a commit. Never part of a name or a subject.
const SEPARATOR: char = '\x1f';

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum RefKind {
    Branch,
    Remote,
    Tag,
    /// HEAD, when it's on no branch.
    Head,
}

/// A name that points at a commit.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Ref {
    pub name: String,
    pub kind: RefKind,
    /// It's what is checked out.
    pub current: bool,
}

/// A line in one row of the graph, from one lane to another.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Edge {
    pub from: usize,
    pub to: usize,
    /// Counts up with every new line of commits; the window picks the color.
    pub color: usize,
}

/// One row of the graph. The commit's dot is in the middle of `lane`.
#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize)]
pub struct GraphRow {
    pub lane: usize,
    pub color: usize,
    /// From the top of the row to its middle.
    pub up: Vec<Edge>,
    /// From the middle to the bottom.
    pub down: Vec<Edge>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CommitRow {
    /// The full id. Empty for the row of changes that aren't committed yet.
    pub id: String,
    pub parents: Vec<String>,
    pub author: String,
    /// When it was written, in seconds since 1970.
    pub time: i64,
    pub subject: String,
    pub refs: Vec<Ref>,
    pub graph: GraphRow,
}

#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize)]
pub struct History {
    /// Stands for this answer. Pass it back to hear only about news.
    pub key: String,
    pub commits: Vec<CommitRow>,
    /// How many lanes the graph needs.
    pub lanes: usize,
    /// There are older commits.
    pub more: bool,
    /// Files with changes that aren't committed. If any, the first row stands for them.
    pub changed: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CommitDetail {
    pub id: String,
    pub parents: Vec<String>,
    pub author: String,
    pub time: i64,
    pub committer: String,
    /// The whole message, subject included.
    pub message: String,
    /// What it changed since its first parent.
    pub files: Vec<FileChange>,
}

impl Git {
    /// The latest `limit` commits of this branch, or of `all` branches. `None`
    /// when nothing changed since the answer with the key `known`.
    pub fn history(&self, all: bool, limit: usize, known: Option<&str>) -> Result<Option<History>> {
        let limit = limit.clamp(1, MAX_COMMITS);
        let status = super::status(self.bin(), self.root()).unwrap_or_default();
        let refs = self.read(&["for-each-ref", "--format=%(objectname) %(refname)"])?;
        let mut hasher = DefaultHasher::new();
        (all, limit, &refs.stdout).hash(&mut hasher);
        (&status.branch, &status.commit, status.changed()).hash(&mut hasher);
        let key = format!("{:016x}", hasher.finish());
        if known == Some(key.as_str()) {
            return Ok(None);
        }

        // One more than asked for says whether there are older ones.
        let count = format!("--max-count={}", limit + 1);
        let mut args = vec![
            "log",
            "--topo-order",
            "--no-show-signature",
            "--decorate=full",
            "--format=%H%x1f%P%x1f%an%x1f%at%x1f%D%x1f%s",
            "-z",
            &count,
        ];
        let born = status.commit.is_some();
        if all {
            args.extend(["--branches", "--remotes", "--tags"]);
        }
        if born {
            args.push("HEAD");
        }
        args.push("--");
        let mut commits = if born || all {
            parse_log(&self.read(&args)?.fields())
        } else {
            Vec::new()
        };
        let more = commits.len() > limit;
        commits.truncate(limit);
        let changed = status.changed();
        if changed > 0 {
            let head = self.commit_id("HEAD")?;
            commits.insert(0, not_committed(head));
        }
        let lanes = draw_graph(&mut commits);
        Ok(Some(History {
            key,
            commits,
            lanes,
            more,
            changed,
        }))
    }

    /// One commit: its message and the files it changed.
    pub fn commit_detail(&self, id: &str) -> Result<CommitDetail> {
        let shown = self.shown_commit(id)?;
        let output = self.read(&[
            "log",
            "-1",
            "--no-show-signature",
            "--format=%H%x1f%P%x1f%an%x1f%at%x1f%cn%x1f%B",
            id,
            "--",
        ])?;
        let text = output.text();
        let parts: Vec<&str> = text.splitn(6, SEPARATOR).collect();
        let [id, parents, author, time, committer, message] = parts[..] else {
            return Err(GitError::Failed(format!("couldn't read commit {id}")));
        };
        let shown: Vec<&str> = shown.iter().map(String::as_str).collect();
        Ok(CommitDetail {
            id: id.to_owned(),
            parents: words(parents),
            author: author.to_owned(),
            time: time.parse().unwrap_or(0),
            committer: committer.to_owned(),
            message: message.trim().to_owned(),
            files: self
                .files_between(&shown)?
                .into_iter()
                // A commit never changes, so neither do its files.
                .map(|file| FileChange {
                    stamp: id.to_owned(),
                    ..file
                })
                .collect(),
        })
    }

    /// The commit `id` stands for, for commands that change something.
    pub(super) fn known_commit(&self, name: &str) -> Result<String> {
        match self.commit_id(name)? {
            Some(id) => Ok(id),
            None => refuse(format!("there's no branch or commit named {name}")),
        }
    }
}

fn words(text: &str) -> Vec<String> {
    text.split_whitespace().map(str::to_owned).collect()
}

/// The row for what isn't committed yet, on top of HEAD.
fn not_committed(head: Option<String>) -> CommitRow {
    CommitRow {
        id: String::new(),
        parents: head.into_iter().collect(),
        author: String::new(),
        time: 0,
        subject: String::new(),
        refs: Vec::new(),
        graph: GraphRow::default(),
    }
}

fn parse_log(fields: &[String]) -> Vec<CommitRow> {
    fields
        .iter()
        .filter_map(|record| {
            let mut parts = record.splitn(6, SEPARATOR);
            Some(CommitRow {
                id: parts.next().filter(|id| !id.is_empty())?.to_owned(),
                parents: words(parts.next()?),
                author: parts.next()?.to_owned(),
                time: parts.next()?.parse().unwrap_or(0),
                refs: parse_refs(parts.next()?),
                subject: parts.next()?.to_owned(),
                graph: GraphRow::default(),
            })
        })
        .collect()
}

/// `HEAD -> refs/heads/main, tag: refs/tags/v1, refs/remotes/origin/main`
fn parse_refs(text: &str) -> Vec<Ref> {
    text.split(", ")
        .filter_map(|text| {
            let (current, text) = match text.strip_prefix("HEAD -> ") {
                Some(text) => (true, text),
                None => (text == "HEAD", text),
            };
            let named = |prefix: &str, kind| {
                text.strip_prefix(prefix).map(|name| Ref {
                    name: name.to_owned(),
                    kind,
                    current,
                })
            };
            named("refs/heads/", RefKind::Branch)
                .or_else(|| named("tag: refs/tags/", RefKind::Tag))
                .or_else(|| {
                    // origin/HEAD only repeats another name.
                    named("refs/remotes/", RefKind::Remote).filter(|r| !r.name.ends_with("/HEAD"))
                })
                .or_else(|| {
                    current.then(|| Ref {
                        name: "HEAD".to_owned(),
                        kind: RefKind::Head,
                        current,
                    })
                })
        })
        .collect()
}

/// Give every commit its place in the graph. Returns how many lanes it needs.
///
/// Commits come children first. A lane is a column that waits for one commit:
/// the parent of the one above it. A commit goes in the leftmost lane waiting
/// for it (every other one joins there), or in a free lane if none does: the
/// tip of a branch. Its first parent keeps the lane, so a branch stays a
/// straight line; other parents (merges) get lanes of their own.
fn draw_graph(commits: &mut [CommitRow]) -> usize {
    struct Lane {
        waits_for: String,
        color: usize,
    }
    fn free(lanes: &mut Vec<Option<Lane>>) -> usize {
        lanes.iter().position(Option::is_none).unwrap_or_else(|| {
            lanes.push(None);
            lanes.len() - 1
        })
    }

    let mut lanes: Vec<Option<Lane>> = Vec::new();
    let mut colors = 0;
    let mut widest = 0;
    let mut new_color = || {
        colors += 1;
        colors - 1
    };
    for commit in commits {
        let own = lanes
            .iter()
            .position(|lane| lane.as_ref().is_some_and(|l| l.waits_for == commit.id));
        let (lane, color) = match own {
            Some(at) => (at, lanes[at].as_ref().map_or(0, |l| l.color)),
            None => (free(&mut lanes), new_color()),
        };
        let mut row = GraphRow {
            lane,
            color,
            ..GraphRow::default()
        };
        for (at, slot) in lanes.iter_mut().enumerate() {
            let Some(open) = slot else { continue };
            let joins = open.waits_for == commit.id;
            row.up.push(Edge {
                from: at,
                to: if joins { lane } else { at },
                color: open.color,
            });
            if joins {
                *slot = None;
            } else {
                row.down.push(Edge {
                    from: at,
                    to: at,
                    color: open.color,
                });
            }
        }
        for (i, parent) in commit.parents.iter().enumerate() {
            let waiting = lanes
                .iter()
                .position(|slot| slot.as_ref().is_some_and(|open| open.waits_for == *parent));
            let (to, color) = match waiting {
                _ if i == 0 => (lane, color),
                Some(at) => (at, lanes[at].as_ref().map_or(0, |l| l.color)),
                None => (free(&mut lanes), new_color()),
            };
            if i == 0 || waiting.is_none() {
                lanes[to] = Some(Lane {
                    waits_for: parent.clone(),
                    color,
                });
            }
            row.down.push(Edge {
                from: lane,
                to,
                color,
            });
        }
        widest = widest.max(lanes.len());
        while lanes.last().is_some_and(Option::is_none) {
            lanes.pop();
        }
        commit.graph = row;
    }
    widest
}

#[cfg(test)]
mod tests {
    use super::super::changes::ChangeKind;
    use super::super::testing::Repo;
    use super::*;

    /// Rows from `"id parent parent"`.
    fn rows(lines: &[&str]) -> Vec<CommitRow> {
        lines
            .iter()
            .map(|line| {
                let mut ids = words(line).into_iter();
                CommitRow {
                    id: ids.next().unwrap(),
                    parents: ids.collect(),
                    ..not_committed(None)
                }
            })
            .collect()
    }

    fn lanes_of(rows: &[CommitRow]) -> Vec<usize> {
        rows.iter().map(|row| row.graph.lane).collect()
    }

    /// What enters a row at the top is what left the row above at the bottom.
    fn assert_connected(rows: &[CommitRow]) {
        for pair in rows.windows(2) {
            let mut below: Vec<_> = pair[0].graph.down.iter().map(|e| (e.to, e.color)).collect();
            let mut above: Vec<_> = pair[1].graph.up.iter().map(|e| (e.from, e.color)).collect();
            below.sort_unstable();
            below.dedup();
            above.sort_unstable();
            assert_eq!(below, above, "between {} and {}", pair[0].id, pair[1].id);
        }
    }

    #[test]
    fn a_straight_line_uses_one_lane() {
        let mut rows = rows(&["c b", "b a", "a"]);
        assert_eq!(draw_graph(&mut rows), 1);
        assert_eq!(lanes_of(&rows), [0, 0, 0]);
        assert!(rows[0].graph.up.is_empty(), "nothing above the tip");
        assert!(rows[2].graph.down.is_empty(), "nothing below the root");
        assert!(rows.iter().all(|row| row.graph.color == 0));
        assert_connected(&rows);
    }

    #[test]
    fn a_branch_and_its_merge() {
        // m merges f into the line c-b-a; f left it at a.
        let mut rows = rows(&["m c f", "f a", "c b", "b a", "a"]);
        assert_eq!(draw_graph(&mut rows), 2);
        assert_eq!(lanes_of(&rows), [0, 1, 0, 0, 0]);
        let edge = |from, to, color| Edge { from, to, color };
        assert_eq!(rows[0].graph.down, [edge(0, 0, 0), edge(0, 1, 1)]);
        assert_eq!(rows[4].graph.up, [edge(0, 0, 0), edge(1, 0, 1)]);
        assert_connected(&rows);
    }

    #[test]
    fn tips_octopus_merges_and_reused_lanes() {
        let mut rows = rows(&[
            "o a b c", "x b", "c r", "b r", "a r", "r", "p q", "q", "lonely",
        ]);
        assert_eq!(draw_graph(&mut rows), 4);
        assert_connected(&rows);
        assert_eq!(rows[8].graph.lane, 0, "freed lanes are used again");
        let colors: std::collections::BTreeSet<_> = rows.iter().map(|r| r.graph.color).collect();
        assert!(colors.len() >= 5, "each line has its own color");
    }

    #[test]
    fn a_parent_past_the_end_leaves_its_lane_open() {
        let mut rows = rows(&["b a"]);
        draw_graph(&mut rows);
        assert_eq!(rows[0].graph.down.len(), 1);
    }

    #[test]
    fn refs_are_sorted_out() {
        let refs = parse_refs(
            "HEAD -> refs/heads/feat/x, tag: refs/tags/v1, refs/remotes/origin/HEAD, \
             refs/remotes/origin/main",
        );
        let shown: Vec<_> = refs
            .iter()
            .map(|r| (r.name.as_str(), r.kind, r.current))
            .collect();
        assert_eq!(
            shown,
            [
                ("feat/x", RefKind::Branch, true),
                ("v1", RefKind::Tag, false),
                ("origin/main", RefKind::Remote, false),
            ]
        );
        assert_eq!(parse_refs("HEAD")[0].kind, RefKind::Head);
        assert!(parse_refs("").is_empty());
    }

    #[test]
    fn a_real_repository() {
        let Some(repo) = Repo::new() else { return };
        let git = repo.open();
        let empty = git.history(false, 10, None).unwrap().unwrap();
        assert!(empty.commits.is_empty() && !empty.more);

        repo.file("a.txt", "1\n");
        repo.commit("first");
        repo.git(&["checkout", "-q", "-b", "side"]);
        repo.file("b.txt", "1\n");
        repo.commit("on the side");
        repo.git(&["checkout", "-q", "main"]);
        repo.file("a.txt", "2\n");
        repo.commit("second: \"quotes\" & đấu");

        let subjects = |history: &History| -> Vec<String> {
            history.commits.iter().map(|c| c.subject.clone()).collect()
        };
        let mine = git.history(false, 10, None).unwrap().unwrap();
        assert_eq!(subjects(&mine), ["second: \"quotes\" & đấu", "first"]);
        assert_eq!(mine.commits[0].author, "Test");
        assert_eq!(mine.commits[0].refs[0].name, "main");
        assert!(mine.commits[0].refs[0].current);
        assert_eq!(
            git.history(true, 10, None).unwrap().unwrap().commits.len(),
            3
        );
        let short = git.history(true, 2, None).unwrap().unwrap();
        assert!(short.more && short.commits.len() == 2);

        // Nothing new, no answer; a change on disk or a commit is news.
        assert_eq!(git.history(false, 10, Some(&mine.key)).unwrap(), None);
        repo.file("c.txt", "1\n");
        let dirty = git.history(false, 10, Some(&mine.key)).unwrap().unwrap();
        assert_eq!((dirty.changed, dirty.commits.len()), (1, 3));
        assert_eq!(dirty.commits[0].id, "");
        assert_connected(&dirty.commits);

        repo.git(&[
            "merge",
            "-q",
            "--no-ff",
            "-m",
            "merge it\n\nwith a body",
            "side",
        ]);
        let merge = repo.git(&["rev-parse", "HEAD"]);
        let detail = git.commit_detail(&merge).unwrap();
        assert_eq!(detail.parents.len(), 2);
        assert_eq!(detail.message, "merge it\n\nwith a body");
        assert_eq!(detail.files.len(), 1, "what the merge brought in");
        assert_eq!(detail.files[0].path, "b.txt");
        let root = repo.git(&["rev-list", "--max-parents=0", "HEAD"]);
        let detail = git.commit_detail(&root).unwrap();
        assert_eq!(detail.files[0].kind, ChangeKind::Added);
        assert!(git.commit_detail("--all").is_err());
        assert!(git.commit_detail("0123456789").is_err());
    }
}
