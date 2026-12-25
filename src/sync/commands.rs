//! MCP servers for a CLI that keeps them in a file we never open: the commands
//! of its own that bring them up to date. The user runs them, we only show them.

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::memory::Servers;
use super::{Server, ServerKind};
use crate::adapters::{self, ServerCommands, ToolId};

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
            Self::Posix => "a POSIX shell, such as bash or zsh",
        }
    }

    /// A line that gives the CLI exactly these arguments. `None` when there is
    /// no way that works everywhere.
    fn line(self, start: &Start, args: &[String]) -> Option<String> {
        // PowerShell gives an argument without a space to a `.cmd` as it is,
        // and there cmd would run what comes after a `&`.
        let for_cmd = |arg: &String| arg.contains(['&', '|', '<', '>', '^', '%']);
        let start = match self {
            Self::PowerShell if args.iter().any(for_cmd) => &start.through_us,
            _ => &start.words,
        };
        let words = start.iter().chain(args);
        let words: Option<Vec<String>> = words.map(|word| self.quote(word)).collect();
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
            // part of it. PowerShell itself also ends a text at curly quotes,
            // and drops a `--%` even in quotes.
            Self::PowerShell => {
                let lost = word.is_empty()
                    || word == "--%"
                    || word.contains(['"', '\u{2018}', '\u{2019}', '\u{201a}', '\u{201b}']);
                let open = word.ends_with('\\') && word.contains(char::is_whitespace);
                (!lost && !open).then(|| format!("'{}'", word.replace('\'', "''")))
            }
            Self::Posix => Some(format!("'{}'", word.replace('\'', r"'\''"))),
        }
    }
}

/// The words that start a CLI.
pub(super) struct Start {
    words: Vec<String>,
    /// The same through `cliws run`, which gives it every argument whole, also
    /// when it's a `.cmd`.
    through_us: Vec<String>,
}

impl Start {
    pub fn of(tool: ToolId, profile: Option<&str>) -> Self {
        let words = |words: &[&str]| words.iter().map(|&word| word.to_owned()).collect();
        let run = ["cliws", "run", tool.as_str()];
        let through_us: Vec<String> = match profile {
            Some(name) => words(&[&run[..], &["--profile", name, "--"]].concat()),
            None => words(&[&run[..], &["--"]].concat()),
        };
        Self {
            words: match profile {
                Some(_) => through_us.clone(),
                None => words(&[adapters::get(tool).binary_name()]),
            },
            through_us,
        }
    }
}

/// Lines for the user to run in [`Shell::here`]. Nothing here ever does.
#[derive(Debug, Default, Clone, PartialEq, Serialize)]
pub struct Commands {
    pub lines: Vec<String>,
    /// What running them does besides.
    pub notes: Vec<String>,
}

#[derive(Debug, Default, PartialEq)]
pub(super) struct Compared {
    pub commands: Commands,
    /// About servers that no line can add.
    pub notes: Vec<String>,
    /// What to remember once the user has seen the commands.
    pub shown: Servers,
}

/// Compare the shared servers with those that were `shown` before. `all`: also
/// those that didn't change since. `start`: what starts the CLI.
pub(super) fn compare(
    kind: &ServerCommands,
    start: &Start,
    shared: &[Server],
    shown: &Servers,
    all: bool,
    shell: Shell,
) -> Compared {
    let mut result = Compared::default();
    let line = |args: Vec<String>| shell.line(start, &args);
    let remove = |result: &mut Compared, name: &str, at_address: bool| {
        let commands = &mut result.commands;
        commands.lines.extend(line((kind.remove)(name)));
        if at_address && kind.remove_forgets_sign_in {
            commands.notes.push(format!(
                "taking out the server {name:?} also forgets your sign-in there, if you had one"
            ));
        }
    };
    for server in shared {
        let name = &server.name;
        let was = Seen::of(shown, name);
        let wanted = Some(remembered(server));
        let is_same = was.server == wanted;
        if is_same && !all {
            result.shown.insert(name.clone(), was.into());
            continue;
        }
        let before = was.at_address().or(was.removed);
        let Some(add) = line((kind.add)(server)) else {
            result.notes.push(format!(
                "there is no command for the server {name:?}: one of its arguments is empty, or \
                 has something in it that can get lost on the way, such as a double quote or a \
                 line break. Add that one yourself"
            ));
            // Not remembered, so that this is said every time.
            if let Some(at_address) = before {
                if was.server.is_some() || all {
                    remove(&mut result, name, at_address);
                }
                result
                    .shown
                    .insert(name.clone(), Seen::gone(at_address).into());
            }
            continue;
        };
        let removed = if is_same { was.removed } else { before };
        if let Some(at_address) = removed
            && (was.server.is_some() || all)
        {
            remove(&mut result, name, at_address);
        }
        result.commands.lines.push(add);
        let seen = Seen {
            server: wanted,
            removed,
        };
        result.shown.insert(name.clone(), seen.into());
    }
    for name in shown.keys() {
        if shared.iter().any(|server| server.name == *name) {
            continue;
        }
        let was = Seen::of(shown, name);
        if let Some(at_address) = was.at_address().or(was.removed) {
            if was.server.is_some() || all {
                remove(&mut result, name, at_address);
            }
            let gone = Seen::gone(at_address);
            result.shown.insert(name.clone(), gone.into());
        }
    }
    result
}

/// What `sync.json` says about a server whose commands were shown. The user may
/// not have run them, so it's enough to show all of them again.
#[derive(Debug, Default, PartialEq, Serialize, Deserialize)]
struct Seen {
    /// As it was added last. `None`: it was taken out.
    server: Option<Value>,
    /// The one before it was taken out, and whether that was at an address.
    removed: Option<bool>,
}

impl Seen {
    fn of(shown: &Servers, name: &str) -> Self {
        let seen = shown.get(name).cloned().map(serde_json::from_value);
        seen.and_then(Result::ok).unwrap_or_default()
    }

    fn gone(at_address: bool) -> Self {
        Self {
            server: None,
            removed: Some(at_address),
        }
    }

    fn at_address(&self) -> Option<bool> {
        self.server.as_ref().map(|server| server["url"].is_string())
    }
}

impl From<Seen> for Value {
    fn from(seen: Seen) -> Self {
        json!({"server": seen.server, "removed": seen.removed})
    }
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

    fn claude(shared: &str, shown: &Servers, all: bool, shell: Shell) -> Compared {
        let kind = adapters::get(ToolId::Claude).server_commands().unwrap();
        compare(
            &kind,
            &Start::of(ToolId::Claude, None),
            &servers_in(shared),
            shown,
            all,
            shell,
        )
    }

    const REMOVE_ISSUES: &str = "claude mcp remove --scope user issues";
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
            assert_eq!(first.commands.lines, [ADD_DOCS, ADD_ISSUES]);
            assert_eq!(first.commands.notes, [""; 0]);

            // Only what changed since.
            let same = claude(&both, &first.shown, false, shell);
            assert_eq!((same.commands.lines.len(), &same.shown), (0, &first.shown));
            let changed = claude(&both.replace("npx", "bunx"), &first.shown, false, shell);
            let add = ADD_ISSUES.replace("npx", "bunx");
            assert_eq!(changed.commands.lines, [REMOVE_ISSUES, &add]);
            assert_eq!(changed.commands.notes, [""; 0]);

            // All of it, for someone who didn't run them.
            let all = claude(&both, &first.shown, true, shell);
            assert_eq!(all.commands.lines, [ADD_DOCS, ADD_ISSUES]);

            // Its sign-in goes too.
            let gone = claude(ISSUES, &first.shown, false, shell);
            assert_eq!(gone.commands.lines, ["claude mcp remove --scope user docs"]);
            assert!(
                gone.commands.notes[0].contains("sign-in"),
                "{:?}",
                gone.commands.notes
            );
        }
    }

    #[test]
    fn someone_who_did_not_run_them_sees_also_what_removes_a_server_again() {
        let shell = Shell::here();
        let see = |shared: &str, shown: &Servers| {
            let once = claude(shared, shown, false, shell);
            // Only once by itself, and all of it when asked, however often.
            assert_eq!(
                claude(shared, &once.shown, false, shell).commands.lines,
                [""; 0]
            );
            let again = claude(shared, &once.shown, true, shell);
            assert_eq!(again.shown, once.shown);
            (
                once.commands.lines,
                again.commands.lines,
                once.shown,
                again.commands.notes,
            )
        };
        let (.., shown, _) = see(ISSUES, &Servers::new());
        let other = ISSUES.replace("npx", "bunx");
        let add = ADD_ISSUES.replace("npx", "bunx");
        let (first, again, shown, _) = see(&other, &shown);
        assert_eq!(first, [REMOVE_ISSUES, &add]);
        assert_eq!(again, first);
        let (first, again, shown, _) = see("", &shown);
        assert_eq!(first, [REMOVE_ISSUES]);
        assert_eq!(again, first);
        // Back again: whoever ran the last one needs only this.
        let (first, again, ..) = see(ISSUES, &shown);
        assert_eq!(first, [ADD_ISSUES]);
        assert_eq!(again, [REMOVE_ISSUES, ADD_ISSUES]);

        let (.., shown, _) = see(DOCS, &Servers::new());
        let (.., notes) = see("", &shown);
        assert!(notes[0].contains("sign-in"), "{notes:?}");
        let (.., notes) = see(&DOCS.replace("/mcp", "/new"), &shown);
        assert!(notes[0].contains("sign-in"), "{notes:?}");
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
            ("a\u{a0}b\\", None, "'a\u{a0}b\\'"),
            ("--%", None, "'--%'"),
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
    fn what_cmd_would_run_goes_through_cliws() {
        // PowerShell gives it to a `claude.cmd` without quotes.
        for url in [
            "https://x.example/mcp?a=1&ver",
            "https://x.example/%USERNAME%",
        ] {
            let text = format!("[mcp_servers.docs]\nurl = '{url}'\n");
            let line = |start: &str| {
                [format!(
                    "{start} mcp add --scope user --transport http docs '{url}'"
                )]
            };
            let lines = |shell| claude(&text, &Servers::new(), false, shell).commands.lines;
            assert_eq!(lines(Shell::PowerShell), line("cliws run claude '--'"));
            assert_eq!(lines(Shell::Posix), line("claude"));
        }
    }

    #[test]
    fn a_server_that_no_line_can_add_is_said_instead() {
        let text = "[mcp_servers.x]\ncommand = 'a'\nargs = ['{\"b\": 1}']\n";
        let commands = claude(text, &Servers::new(), false, Shell::PowerShell);
        assert_eq!(commands.commands.lines, [""; 0]);
        assert!(commands.notes[0].contains("\"x\""), "{:?}", commands.notes);
        // Every time, as long as it's so.
        assert_eq!(commands.shown, Servers::new());
        // The one before it goes all the same.
        let before = "[mcp_servers.x]\ncommand = 'a'\n";
        let before = claude(before, &Servers::new(), false, Shell::PowerShell).shown;
        let commands = claude(text, &before, false, Shell::PowerShell);
        assert_eq!(
            commands.commands.lines,
            ["claude mcp remove --scope user x"]
        );
        let commands = claude(text, &commands.shown, false, Shell::PowerShell);
        assert_eq!(
            (commands.commands.lines.len(), commands.notes.len()),
            (0, 1)
        );
        assert_eq!(
            claude(text, &Servers::new(), false, Shell::Posix)
                .commands
                .lines
                .len(),
            1
        );
    }
}
