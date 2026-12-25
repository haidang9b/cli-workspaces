//! The parts of the development flow a machine can check: every skill in
//! `.claude/skills` is well formed and has an eval, and the specs and tickets
//! in `specs/` say what `specs/README.md` allows. Whether a skill works is
//! what its eval is for (`build.cmd eval`). Also that the window tests leave
//! the computer usable while they run.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

fn root() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
}

fn read(path: &Path) -> String {
    fs::read_to_string(path)
        .unwrap_or_else(|err| panic!("{}: {err}", path.display()))
        .replace("\r\n", "\n")
}

/// What's in `dir`, sorted; nothing if it doesn't exist.
fn entries(dir: &Path) -> Vec<PathBuf> {
    let mut all: Vec<_> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .map(|entry| entry.unwrap().path())
        .collect();
    all.sort();
    all
}

fn name(path: &Path) -> String {
    path.file_name().unwrap().to_string_lossy().into_owned()
}

/// The value of a `Key: value` line.
fn value<'a>(text: &'a str, key: &str) -> Option<&'a str> {
    text.lines()
        .find_map(|line| line.strip_prefix(key)?.strip_prefix(':'))
        .map(str::trim)
}

fn skills() -> Vec<PathBuf> {
    let all: Vec<_> = entries(&root().join(".claude/skills"))
        .into_iter()
        .filter(|path| path.is_dir())
        .collect();
    assert!(!all.is_empty(), "no skills found");
    all
}

#[test]
fn every_skill_has_an_eval() {
    let missing: Vec<_> = skills()
        .iter()
        .filter(|skill| {
            !entries(&skill.join("evals"))
                .iter()
                .any(|file| name(file).ends_with(".eval.mjs"))
        })
        .map(|skill| name(skill))
        .collect();
    assert!(
        missing.is_empty(),
        "skills without evals/<case>.eval.mjs: {missing:?}; see specs/evals.md"
    );
}

#[test]
fn every_skill_is_named_after_its_directory_and_says_when_to_use_it() {
    for skill in skills() {
        let text = read(&skill.join("SKILL.md"));
        let front = text
            .strip_prefix("---\n")
            .and_then(|rest| rest.split_once("\n---\n"))
            .unwrap_or_else(|| panic!("{}: no front matter", name(&skill)))
            .0;
        assert_eq!(value(front, "name"), Some(name(&skill).as_str()));
        let description = value(front, "description").unwrap_or_default();
        assert!(
            (40..=1024).contains(&description.len()),
            "{}: a description of {} characters",
            name(&skill),
            description.len()
        );
    }
}

/// `[text](target)` links to files, in the skills, the specs and the glossary.
#[test]
fn links_lead_somewhere() {
    let mut files = vec![root().join("GLOSSARY.md")];
    let mut dirs = vec![root().join(".claude"), root().join("specs")];
    // Where Claude Code puts other checkouts of this repository, builds and all.
    let worktrees = root().join(".claude/worktrees");
    while let Some(dir) = dirs.pop() {
        for path in entries(&dir) {
            if path == worktrees {
                continue;
            }
            if path.is_dir() {
                dirs.push(path);
            } else if path.extension().is_some_and(|ext| ext == "md") {
                files.push(path);
            }
        }
    }
    for file in files {
        let text = read(&file);
        for link in text.split("](").skip(1) {
            let target = link.split([')', '#']).next().unwrap_or_default();
            // `<slug>` is a placeholder in a template.
            if target.is_empty() || target.contains("://") || target.contains('<') {
                continue;
            }
            assert!(
                file.parent().unwrap().join(target).exists(),
                "{} links to {target}, which doesn't exist",
                file.display()
            );
        }
    }
}

#[test]
fn specs_and_tickets_are_well_formed() {
    for feature in entries(&root().join("specs")) {
        let spec = feature.join("spec.md");
        if !spec.exists() {
            continue;
        }
        let spec_status = value(&read(&spec), "Status").unwrap_or_default().to_owned();
        assert!(
            ["draft", "agreed", "shipped"].contains(&spec_status.as_str()),
            "{}: status {spec_status:?}",
            spec.display()
        );

        let tickets: BTreeMap<String, String> = entries(&feature.join("tickets"))
            .iter()
            .map(|path| (name(path), read(path)))
            .collect();
        let status = |number: &str| {
            tickets
                .iter()
                .find(|(file, _)| file.starts_with(&format!("{number}-")))
                .map(|(_, text)| value(text, "Status").unwrap_or_default())
        };
        for (file, text) in &tickets {
            let at = format!("{}/{file}", name(&feature));
            let own = value(text, "Status").unwrap_or_default();
            assert!(
                ["todo", "in progress", "done", "dropped"].contains(&own),
                "{at}: status {own:?}"
            );
            assert!(
                own != "done" || !text.contains("- [ ]"),
                "{at} is done, but has open boxes"
            );
            assert!(
                spec_status != "shipped" || ["done", "dropped"].contains(&own),
                "{at} is {own}, but its spec is shipped"
            );
            let blockers = value(text, "Blocked by")
                .unwrap_or_else(|| panic!("{at} has no \"Blocked by:\" line (\"none\" is fine)"));
            for blocker in blockers.split(',').map(str::trim) {
                if blocker == "none" {
                    continue;
                }
                let blocker_status =
                    status(blocker).unwrap_or_else(|| panic!("{at}: no ticket {blocker}"));
                assert!(
                    own != "done" || ["done", "dropped"].contains(&blocker_status),
                    "{at} is done, but ticket {blocker} is {blocker_status}"
                );
            }
        }
    }
}

/// Each window is a whole browser. Thirty at once, as it once was, take all of
/// the processor, and tests fail because nothing answers in time.
#[test]
fn the_window_tests_open_few_windows_at_once() {
    let script = read(&root().join("build.cmd"));
    let run = script
        .lines()
        .find(|line| line.starts_with("node --test") && line.contains("desktop/e2e"))
        .unwrap();
    let at = |what: &str| {
        run.find(what)
            .unwrap_or_else(|| panic!("no {what} in: {run}"))
    };
    // Node doesn't look at options after the files, and says nothing about them.
    assert!(at("--test-concurrency=1") < at("%ARGS%"), "{run}");
    assert!(at("%ARGS%") < at("desktop/e2e"), "{run}");

    for file in entries(&root().join("desktop/e2e")) {
        for line in read(&file)
            .lines()
            .filter(|line| line.contains("concurrency:"))
        {
            assert!(
                line.contains("{ concurrency: WINDOWS }"),
                "{}: {line}",
                name(&file)
            );
        }
    }
}
