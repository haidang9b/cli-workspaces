//! `termdock doctor`: which CLIs are installed and where they keep things.
//!
//! Read-only. It runs `<tool> --version` and checks whether paths exist; it
//! never opens a tool's files.

use std::fmt::Write as _;
use std::path::PathBuf;
use std::thread;

use anyhow::Result;
use serde::Serialize;

use crate::adapters::{self, Adapter, PathKind, ToolId};
use crate::detect;
use crate::paths::Paths;

#[derive(Debug, Serialize)]
pub struct ToolReport {
    pub tool: ToolId,
    pub name: &'static str,
    pub binary: Option<PathBuf>,
    pub version: Option<String>,
    pub paths: Vec<PathStatus>,
}

#[derive(Debug, Serialize)]
pub struct PathStatus {
    pub label: &'static str,
    pub path: PathBuf,
    pub kind: PathKind,
    pub exists: bool,
}

pub fn cmd(paths: &Paths, json: bool) -> Result<()> {
    let reports = run(paths, &adapters::all());
    if json {
        println!("{}", serde_json::to_string_pretty(&reports)?);
    } else {
        print!("{}", render(&reports));
    }
    Ok(())
}

/// Check every adapter. Version checks run in parallel because some CLIs are slow to start.
pub fn run(paths: &Paths, adapters: &[Box<dyn Adapter>]) -> Vec<ToolReport> {
    thread::scope(|scope| {
        let handles: Vec<_> = adapters
            .iter()
            .map(|adapter| scope.spawn(move || check(paths, adapter.as_ref())))
            .collect();
        handles
            .into_iter()
            .zip(adapters)
            .map(|(handle, adapter)| {
                handle.join().unwrap_or_else(|_| {
                    // A panic inside one check must not hide the other tools.
                    tracing::error!(tool = %adapter.id(), "doctor check panicked");
                    check_paths_only(paths, adapter.as_ref())
                })
            })
            .collect()
    })
}

fn check(paths: &Paths, adapter: &dyn Adapter) -> ToolReport {
    let mut report = check_paths_only(paths, adapter);
    report.binary = detect::find_binary(adapter.binary_name(), paths);
    report.version = report
        .binary
        .as_deref()
        .and_then(|binary| detect::read_version(binary, detect::VERSION_TIMEOUT));
    report
}

fn check_paths_only(paths: &Paths, adapter: &dyn Adapter) -> ToolReport {
    let paths = adapter
        .known_paths(paths)
        .into_iter()
        .map(|known| PathStatus {
            exists: match known.kind {
                PathKind::File => known.path.is_file(),
                PathKind::Dir => known.path.is_dir(),
            },
            label: known.label,
            path: known.path,
            kind: known.kind,
        })
        .collect();
    ToolReport {
        tool: adapter.id(),
        name: adapter.display_name(),
        binary: None,
        version: None,
        paths,
    }
}

pub fn render(reports: &[ToolReport]) -> String {
    let mut out = String::new();
    let label_width = reports
        .iter()
        .flat_map(|report| report.paths.iter().map(|status| status.label.len()))
        .chain(["version".len()])
        .max()
        .unwrap_or(0);

    for report in reports {
        let _ = writeln!(out, "{} ({})", report.name, report.tool);
        match &report.binary {
            Some(binary) => {
                let _ = writeln!(
                    out,
                    "  [ok]      {:label_width$}  {}",
                    "binary",
                    binary.display()
                );
                let version = report
                    .version
                    .as_deref()
                    .unwrap_or("(could not read; it may be slow to start, try again)");
                let _ = writeln!(out, "            {:label_width$}  {version}", "version");
            }
            None => {
                let _ = writeln!(
                    out,
                    "  [missing] {:label_width$}  not found on PATH",
                    "binary"
                );
            }
        }
        for status in &report.paths {
            let mark = if status.exists {
                "[ok]     "
            } else {
                "[missing]"
            };
            let _ = writeln!(
                out,
                "  {mark} {:label_width$}  {}",
                status.label,
                status.path.display()
            );
        }
        out.push('\n');
    }

    let installed = reports
        .iter()
        .filter(|report| report.binary.is_some())
        .count();
    let _ = writeln!(out, "{installed} of {} CLIs found on PATH.", reports.len());
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reports_existing_and_missing_paths() {
        let tmp = tempfile::tempdir().unwrap();
        let paths = Paths::under(tmp.path());
        std::fs::create_dir_all(paths.in_home(".claude/projects")).unwrap();
        std::fs::write(paths.in_home(".claude/settings.json"), "{}").unwrap();

        let reports = run(&paths, &[adapters::get(ToolId::Claude)]);
        let claude = &reports[0];

        assert_eq!(claude.tool, ToolId::Claude);
        assert_eq!(claude.binary, None, "the test bin dir is empty");
        let exists = |label: &str| {
            claude
                .paths
                .iter()
                .find(|s| s.label == label)
                .unwrap()
                .exists
        };
        assert!(exists("settings"));
        assert!(exists("sessions"));
        assert!(!exists("user state + MCP"));
    }

    #[test]
    fn a_file_where_a_dir_is_expected_counts_as_missing() {
        let tmp = tempfile::tempdir().unwrap();
        let paths = Paths::under(tmp.path());
        std::fs::create_dir_all(paths.in_home(".claude")).unwrap();
        std::fs::write(paths.in_home(".claude/projects"), "not a dir").unwrap();

        let reports = run(&paths, &[adapters::get(ToolId::Claude)]);
        let sessions = reports[0]
            .paths
            .iter()
            .find(|s| s.label == "sessions")
            .unwrap();
        assert!(!sessions.exists);
    }

    #[test]
    fn render_lists_every_tool_and_a_summary() {
        let tmp = tempfile::tempdir().unwrap();
        let paths = Paths::under(tmp.path());
        let reports = run(&paths, &adapters::all());
        let text = render(&reports);

        for name in [
            "Claude Code",
            "GitHub Copilot CLI",
            "Gemini CLI",
            "Codex CLI",
        ] {
            assert!(text.contains(name), "missing {name} in:\n{text}");
        }
        assert!(text.contains("not found on PATH"));
        assert!(text.ends_with("0 of 4 CLIs found on PATH.\n"));
    }
}
