//! Starting `.cmd` / `.bat` programs safely on Windows.
//!
//! npm installs CLIs such as `gemini` as `gemini.cmd` shims, and running a
//! batch file means going through `cmd.exe`, whose argument parsing is unsafe
//! for arbitrary text (Rust CVE-2024-24576, "BatBadBut"). So:
//! - an npm shim is read and run the way it would run itself:
//!   `node [node flags] <script.js> args...`, with no `cmd.exe` involved;
//! - any other batch file is started only if every argument is plain text
//!   that `cmd.exe` can't misread.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use super::PtyError;

/// The program and arguments to actually start for `program args`.
pub fn resolve(
    program: &Path,
    args: &[OsString],
    node: Option<&Path>,
) -> Result<(PathBuf, Vec<OsString>), PtyError> {
    if !is_batch_file(program) {
        return Ok((program.to_path_buf(), args.to_vec()));
    }
    if let Some(dir) = program.parent()
        && let Ok(text) = std::fs::read_to_string(program)
        && let Some(target) = parse_npm_shim(&text, dir)
    {
        let local_node = dir.join("node.exe");
        let node = if local_node.is_file() {
            Some(local_node)
        } else {
            node.map(Path::to_path_buf)
        };
        if let Some(node) = node {
            let mut all = target;
            all.extend(args.iter().cloned());
            return Ok((node, all));
        }
    }
    if let Some(bad) = args.iter().find(|arg| !is_plain(arg)) {
        return Err(PtyError::UnsafeArgument {
            program: program.display().to_string(),
            arg: bad.to_string_lossy().into_owned(),
        });
    }
    Ok((program.to_path_buf(), args.to_vec()))
}

fn is_batch_file(program: &Path) -> bool {
    program
        .extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case("cmd") || ext.eq_ignore_ascii_case("bat"))
}

/// Text `cmd.exe` passes through unchanged.
fn is_plain(arg: &OsString) -> bool {
    arg.to_str().is_some_and(|text| {
        !text.is_empty()
            && text
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || "-_./:=@,+\\".contains(c))
    })
}

/// The node arguments an npm `cmd-shim` runs, e.g.
/// `["--no-warnings=DEP0040", "<dir>\node_modules\@google\gemini-cli\dist\index.js"]`.
///
/// Recognizes the launch line of current shims:
/// `... "%_prog%" [flags] "%dp0%\path\to\script.js" %*`
pub fn parse_npm_shim(text: &str, dir: &Path) -> Option<Vec<OsString>> {
    let line = text
        .lines()
        .map(str::trim)
        .find(|line| line.contains("\"%_prog%\"") && line.ends_with("%*"))?;
    let rest = &line[line.find("\"%_prog%\"")? + "\"%_prog%\"".len()..];
    let rest = rest.strip_suffix("%*")?;

    let mut out = Vec::new();
    for token in split_tokens(rest)? {
        let expanded = if let Some(relative) = token
            .strip_prefix("%dp0%\\")
            .or_else(|| token.strip_prefix("%~dp0\\"))
        {
            dir.join(relative).into_os_string()
        } else {
            OsString::from(token)
        };
        // Anything else that cmd would expand means this isn't a shape we know.
        if expanded.to_string_lossy().contains('%') {
            return None;
        }
        out.push(expanded);
    }
    let script = PathBuf::from(out.last()?);
    script.is_absolute().then_some(out)
}

/// Split on spaces, keeping "quoted parts" together. `None` on an unclosed quote.
fn split_tokens(text: &str) -> Option<Vec<String>> {
    let mut tokens = Vec::new();
    let mut current = String::new();
    let mut quoted = false;
    let mut in_token = false;
    for c in text.chars() {
        match c {
            '"' => {
                quoted = !quoted;
                in_token = true;
            }
            ' ' | '\t' if !quoted => {
                if in_token {
                    tokens.push(std::mem::take(&mut current));
                    in_token = false;
                }
            }
            _ => {
                current.push(c);
                in_token = true;
            }
        }
    }
    if quoted {
        return None;
    }
    if in_token {
        tokens.push(current);
    }
    Some(tokens)
}

#[cfg(test)]
mod tests {
    use super::*;

    const GEMINI_SHIM: &str = r#"@ECHO off
GOTO start
:find_dp0
SET dp0=%~dp0
EXIT /b
:start
SETLOCAL
CALL :find_dp0

IF EXIST "%dp0%\node.exe" (
  SET "_prog=%dp0%\node.exe"
) ELSE (
  SET "_prog=node"
  SET PATHEXT=%PATHEXT:;.JS;=;%
)

endLocal & goto #_undefined_# 2>NUL || title %COMSPEC% & "%_prog%" --no-warnings=DEP0040 "%dp0%\node_modules\@google\gemini-cli\dist\index.js" %*
"#;

    fn root() -> PathBuf {
        if cfg!(windows) {
            PathBuf::from(r"C:\npm")
        } else {
            PathBuf::from("/npm")
        }
    }

    #[test]
    fn reads_the_node_script_from_an_npm_shim() {
        let args = parse_npm_shim(GEMINI_SHIM, &root()).unwrap();
        assert_eq!(args.len(), 2);
        assert_eq!(args[0], "--no-warnings=DEP0040");
        assert_eq!(
            PathBuf::from(&args[1]),
            root().join(r"node_modules\@google\gemini-cli\dist\index.js")
        );
    }

    #[test]
    fn ignores_files_that_are_not_npm_shims() {
        assert_eq!(parse_npm_shim("@echo off\r\necho hi\r\n", &root()), None);
        let odd = "\"%_prog%\" \"%dp0%\\x.js\" %OTHER% %*";
        assert_eq!(parse_npm_shim(odd, &root()), None);
    }

    #[test]
    fn plain_programs_pass_through() {
        let args = vec![OsString::from("--resume"), OsString::from("a b")];
        let (program, out) = resolve(Path::new("/usr/bin/claude"), &args, None).unwrap();
        assert_eq!(program, PathBuf::from("/usr/bin/claude"));
        assert_eq!(out, args);
    }

    #[test]
    fn batch_files_refuse_arguments_cmd_could_misread() {
        let tmp = tempfile::tempdir().unwrap();
        let script = tmp.path().join("tool.cmd");
        std::fs::write(&script, "@echo off\r\necho %*\r\n").unwrap();
        let ok = resolve(&script, &[OsString::from("--model=x/y")], None);
        assert!(ok.is_ok());
        for bad in ["a&b", "\"x\"", "%PATH%", "a b", "x|y", "!x!", "a^b", ""] {
            let err = resolve(&script, &[OsString::from(bad)], None).unwrap_err();
            assert!(matches!(err, PtyError::UnsafeArgument { .. }), "{bad:?}");
        }
    }

    #[test]
    fn npm_shims_run_through_node_with_any_arguments() {
        let tmp = tempfile::tempdir().unwrap();
        let shim = tmp.path().join("gemini.cmd");
        std::fs::write(&shim, GEMINI_SHIM).unwrap();
        let node = tmp.path().join("node-bin").join("node.exe");
        let args = [OsString::from("prompt with \"quotes\" & stuff")];
        let (program, out) = resolve(&shim, &args, Some(&node)).unwrap();
        assert_eq!(program, node);
        assert_eq!(out.last().unwrap(), &args[0]);
        assert!(PathBuf::from(&out[1]).ends_with("index.js"));
    }
}
