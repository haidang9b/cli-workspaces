//! One command line as the program of a session, run by the user's shell the
//! way it would be if they typed it there. When the line ends, so does the
//! shell. Nothing is ever typed into it.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use super::SpawnSpec;

/// Where cmd finds the line it runs; see [`run_line`].
const LINE_VAR: &str = "CLIWS_COMMAND";

/// What to start so that `shell` runs `line` in `cwd`.
///
/// Every shell but cmd gets the line as one argument, and reads it back as it
/// was. (Except Git Bash on Windows, which takes two backslashes in an argument
/// for one.)
///
/// cmd doesn't understand the `\"` that quotes in an argument become on the way:
/// portable-pty builds the command line, and doesn't take one as it is. So the
/// line goes in a variable, and one cmd starts another with it. `!NAME!` is
/// filled in after that first cmd has looked for quotes, `&` and `%`, so it
/// leaves them all to the second one.
pub fn run_line(
    shell: PathBuf,
    line: &str,
    cwd: &Path,
    mut env: Vec<(String, OsString)>,
) -> SpawnSpec {
    let name = shell
        .file_stem()
        .map(|stem| stem.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    let args = match name.as_str() {
        "cmd" => {
            // `/s /c "..."`: only the outer quotes go, whatever is between them.
            env.push((LINE_VAR.to_owned(), format!("\"{line}\"").into()));
            let mut args: Vec<OsString> = ["/d", "/v:on", "/c"].map(Into::into).to_vec();
            args.push(shell.clone().into_os_string());
            args.extend(["/d", "/s", "/c"].map(Into::into));
            args.push(format!("!{LINE_VAR}!").into());
            args
        }
        "powershell" | "pwsh" => vec!["-Command".into(), line.into()],
        _ => vec!["-c".into(), line.into()],
    };
    SpawnSpec {
        program: shell,
        args,
        cwd: cwd.to_path_buf(),
        env,
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc;
    use std::time::{Duration, Instant};

    use super::super::{Event, Session, Size};
    use super::*;

    /// Run `line` in a real pseudo-terminal until it ends with code 3 and the
    /// screen shows `expected`.
    #[track_caller]
    fn check(shell: impl Into<PathBuf>, line: &str, expected: &[&str]) {
        let env = vec![("CLIWS_T".to_owned(), "val ue".into())];
        let spec = run_line(shell.into(), line, &std::env::temp_dir(), env);
        let (tx, rx) = mpsc::channel();
        let mut session = Session::spawn(&spec, Size::new(10, 100), None, move |event| {
            let _ = tx.send(event);
        })
        .unwrap();
        let deadline = Instant::now() + Duration::from_secs(20);
        let mut shown = Vec::new();
        let mut code = None;
        while Instant::now() < deadline && (code.is_none() || shown != expected) {
            if let Ok(Event::Output(bytes)) = rx.recv_timeout(Duration::from_millis(50)) {
                session.feed(&bytes);
            }
            let screen = session.screen().contents();
            shown = screen
                .lines()
                .map(|row| row.trim_end().to_owned())
                .collect();
            code = session.try_wait();
        }
        assert_eq!(
            (shown, code),
            (expected.iter().map(|s| (*s).to_owned()).collect(), Some(3)),
            "{line}"
        );
    }

    #[cfg(windows)]
    #[test]
    fn a_line_reaches_cmd_as_if_it_was_typed_there() {
        let cmd = std::env::var_os("COMSPEC").unwrap();
        check(
            &cmd,
            r#"echo "a  b" && echo %CLIWS_T%^& %NOPE%!CLIWS_T!& echo "x & y" C:\dir\& exit 3"#,
            &[r#""a  b""#, "val ue& %NOPE%!CLIWS_T!", r#""x & y" C:\dir\"#],
        );
        // A quoted program first, and a quote at the end.
        let line = format!(r#""{}" /d /c "echo hi& exit 3""#, cmd.to_string_lossy());
        check(&cmd, &line, &["hi"]);
    }

    #[cfg(unix)]
    #[test]
    fn a_line_reaches_sh_as_if_it_was_typed_there() {
        check(
            "/bin/sh",
            r#"echo "a  b" && echo "$CLIWS_T" 'x & y' C:\\dir; exit 3"#,
            &["a  b", r"val ue x & y C:\dir"],
        );
    }

    /// PowerShell isn't started here: it would run the profile of whoever runs the tests.
    #[test]
    fn other_shells_get_the_line_as_one_argument() {
        let line = r#"echo "a  b"; npm start"#;
        for (shell, option) in [
            ("zsh", "-c"),
            ("bash.exe", "-c"),
            ("pwsh", "-Command"),
            ("PowerShell.EXE", "-Command"),
        ] {
            let spec = run_line(shell.into(), line, Path::new("."), Vec::new());
            assert_eq!(spec.program, Path::new(shell));
            assert_eq!(spec.args, [option, line].map(OsString::from));
            assert!(spec.env.is_empty());
        }
    }
}
