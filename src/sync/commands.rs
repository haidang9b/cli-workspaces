//! MCP servers for a CLI that keeps them in a file we never open: the commands
//! of its own that bring them up to date. The user runs them, we only show them.

use serde_json::{Value, json};

use super::memory::Servers;
use super::{Server, ServerKind};
use crate::adapters::ServerCommands;

/// The shell the lines are written for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shell {
    /// Windows PowerShell 5.1 and PowerShell 7.
    PowerShell,
    Posix,
}

impl Shell {
    pub fn here() -> Self {
        if cfg!(windows) {
            Self::PowerShell
        } else {
            Self::Posix
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::PowerShell => "PowerShell",
            Self::Posix => "your shell",
        }
    }

    /// `words` as a line that gives a program exactly these arguments. `None`
    /// when there is no way that works everywhere.
    fn line(self, words: &[String]) -> Option<String> {
        let words: Option<Vec<String>> = words.iter().map(|word| self.quote(word)).collect();
        Some(words?.join(" "))
    }

    fn quote(self, word: &str) -> Option<String> {
        if word.contains(char::is_control) {
            return None;
        }
        // An option or a word that no shell reads as something else.
        let name = word.trim_start_matches('-');
        let dashes = word.len() - name.len();
        let plain = |c: char| c.is_ascii_alphanumeric() || (dashes == 0 && "./:_-".contains(c));
        let plain = |c: char| plain(c) || c == '-';
        let is_plain = dashes <= 2
            && name.starts_with(|c: char| c.is_ascii_alphabetic())
            && name.chars().all(plain);
        if is_plain {
            return Some(word.to_owned());
        }
        match self {
            // 5.1 loses an empty argument and double quotes, and takes a `\`
            // before the quote it puts around an argument with a space for
            // part of it. PowerShell itself also ends a text at curly quotes.
            Self::PowerShell => {
                let lost = word.is_empty()
                    || word.contains(['"', '\u{2018}', '\u{2019}', '\u{201a}', '\u{201b}']);
                let open = word.ends_with('\\') && word.contains(' ');
                (!lost && !open).then(|| format!("'{}'", word.replace('\'', "''")))
            }
            Self::Posix => Some(format!("'{}'", word.replace('\'', r"'\''"))),
        }
    }
}

/// What the user has to run.
#[derive(Debug, Default, PartialEq)]
pub(super) struct Commands {
    pub lines: Vec<String>,
    pub notes: Vec<String>,
    /// The servers the CLI has once they did.
    pub shown: Servers,
}

/// Compare the shared servers with those that were `shown` before. `all`: also
/// those that didn't change since. `start`: what starts the CLI.
pub(super) fn compare(
    kind: &ServerCommands,
    start: &[String],
    shared: &[Server],
    shown: &Servers,
    all: bool,
    shell: Shell,
) -> Commands {
    let mut result = Commands::default();
    let line = |args: Vec<String>| shell.line(&[start, &args].concat());
    let remove = |result: &mut Commands, name: &str, was: &Value| {
        result.lines.extend(line((kind.remove)(name)));
        if was["url"].is_string() {
            result.notes.push(format!(
                "taking out the server {name:?} also makes it forget your sign-in there, if you \
                 had one"
            ));
        }
    };
    for server in shared {
        let name = &server.name;
        let wanted = remembered(server);
        let was = shown.get(name);
        result.shown.insert(name.clone(), wanted.clone());
        if was == Some(&wanted) && !all {
            continue;
        }
        if let Some(was) = was.filter(|was| **was != wanted) {
            remove(&mut result, name, was);
        }
        match line((kind.add)(server)) {
            Some(line) => result.lines.push(line),
            None => result.notes.push(format!(
                "no command for the server {name:?} works in every {}, because one of its \
                 arguments has something in it that gets lost, such as a double quote. Add it by \
                 hand",
                shell.name()
            )),
        }
    }
    for (name, was) in shown {
        if !shared.iter().any(|server| server.name == *name) {
            remove(&mut result, name, was);
        }
    }
    result
}

/// What of a server makes its command another one.
fn remembered(server: &Server) -> Value {
    match &server.kind {
        ServerKind::Program {
            command,
            args,
            env,
            env_vars,
        } => json!({"command": command, "args": args, "env": env, "env_vars": env_vars}),
        ServerKind::Address {
            url,
            bearer_token_env_var,
            env_http_headers,
        } => json!({
            "url": url,
            "bearer_token_env_var": bearer_token_env_var,
            "env_http_headers": env_http_headers,
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::super::servers_in;
    use super::*;
    use crate::adapters::{self, ToolId};

    fn claude(shared: &str, shown: &Servers, all: bool, shell: Shell) -> Commands {
        let kind = adapters::get(ToolId::Claude).server_commands().unwrap();
        let start = ["claude".to_owned()];
        compare(&kind, &start, &servers_in(shared), shown, all, shell)
    }

    const ISSUES: &str = "[mcp_servers.issues]\ncommand = 'npx'\nargs = ['-y', 'issues']\n\
                          env = { LEVEL = 'very high' }\nenv_vars = ['ISSUES_TOKEN']\n";
    const DOCS: &str = "[mcp_servers.docs]\nurl = 'https://x.example/mcp'\n\
                        bearer_token_env_var = 'DOCS_TOKEN'\n";
    const ADD_ISSUES: &str = "claude mcp add --scope user --env 'LEVEL=very high' --env \
                              'ISSUES_TOKEN=${ISSUES_TOKEN}' --transport stdio issues '--' npx -y \
                              issues";
    const ADD_DOCS: &str = "claude mcp add --scope user --header 'Authorization: Bearer \
                            ${DOCS_TOKEN}' --transport http docs https://x.example/mcp";

    #[test]
    fn a_new_server_is_added_a_changed_one_replaced_and_one_that_is_gone_removed() {
        for shell in [Shell::PowerShell, Shell::Posix] {
            let both = format!("{DOCS}{ISSUES}");
            let first = claude(&both, &Servers::new(), false, shell);
            assert_eq!(first.lines, [ADD_DOCS, ADD_ISSUES]);
            assert_eq!(first.notes, [""; 0]);

            // Only what changed since.
            let same = claude(&both, &first.shown, false, shell);
            assert_eq!((same.lines.len(), &same.shown), (0, &first.shown));
            let changed = claude(&both.replace("npx", "bunx"), &first.shown, false, shell);
            let add = ADD_ISSUES.replace("npx", "bunx");
            let remove = "claude mcp remove --scope user issues";
            assert_eq!(changed.lines, [remove, &add]);
            assert_eq!(changed.notes, [""; 0]);

            // All of it, for someone who didn't run them.
            let all = claude(&both, &first.shown, true, shell);
            assert_eq!(all.lines, [ADD_DOCS, ADD_ISSUES]);

            // Its sign-in goes too.
            let gone = claude(ISSUES, &first.shown, false, shell);
            assert_eq!(gone.lines, ["claude mcp remove --scope user docs"]);
            assert!(gone.notes[0].contains("sign-in"), "{:?}", gone.notes);
            assert_eq!(gone.shown.len(), 1);
        }
    }

    #[test]
    fn an_argument_is_quoted_for_the_shell() {
        for (word, powershell, posix) in [
            ("npx", Some("npx"), "npx"),
            ("-y", Some("-y"), "-y"),
            ("--dry-run", Some("--dry-run"), "--dry-run"),
            ("C:/a/b.js", Some("C:/a/b.js"), "C:/a/b.js"),
            ("--", Some("'--'"), "'--'"),
            ("-a.b", Some("'-a.b'"), "'-a.b'"),
            ("1.50", Some("'1.50'"), "'1.50'"),
            ("a b", Some("'a b'"), "'a b'"),
            ("${A}", Some("'${A}'"), "'${A}'"),
            ("it's", Some("'it''s'"), r"'it'\''s'"),
            ("a,b;c&d|e", Some("'a,b;c&d|e'"), "'a,b;c&d|e'"),
            (r"C:\a b\c", Some(r"'C:\a b\c'"), r"'C:\a b\c'"),
            (r"C:\a b\", None, r"'C:\a b\'"),
            (r#"{"a":1}"#, None, r#"'{"a":1}'"#),
            ("it\u{2019}s", None, "'it\u{2019}s'"),
            ("", None, "''"),
        ] {
            assert_eq!(Shell::PowerShell.quote(word).as_deref(), powershell);
            assert_eq!(Shell::Posix.quote(word).as_deref(), Some(posix));
        }
        assert_eq!(Shell::Posix.quote("a\nb"), None);
    }

    #[test]
    fn a_server_that_no_line_can_add_is_said_instead() {
        let text = "[mcp_servers.x]\ncommand = 'a'\nargs = ['{\"b\": 1}']\n";
        let commands = claude(text, &Servers::new(), false, Shell::PowerShell);
        assert_eq!(commands.lines, [""; 0]);
        assert!(commands.notes[0].contains("\"x\""), "{:?}", commands.notes);
        assert_eq!(
            claude(text, &Servers::new(), false, Shell::Posix)
                .lines
                .len(),
            1
        );
    }
}
