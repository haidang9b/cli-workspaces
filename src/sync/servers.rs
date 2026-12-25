//! The MCP servers in the user's `mcp.toml`, in the words of Codex CLI's own
//! format: it's the one that names a variable instead of holding a text that
//! stands for it, so a key has no place to go.

use std::collections::BTreeMap;

use serde_json::{Map, Value as Json};
use toml::{Table, Value};

use super::secrets;
use crate::adapters;

/// The table they are in.
const SERVERS: &str = "mcp_servers";
const PROGRAM: [&str; 4] = ["command", "args", "env", "env_vars"];
const ADDRESS: [&str; 3] = ["url", "bearer_token_env_var", "env_http_headers"];

/// What `cliws sync --init` puts in the file. The lines with a `#` right
/// before the text are the example.
pub(super) const TEMPLATE: &str = r##"# MCP servers for all your CLIs. Take the # away to use an example.
# Never write a key here. Name the environment variable that has it.

# A program on this computer:

#[mcp_servers.issues]
#command = "npx"
#args = ["-y", "@example/issues-mcp"]
#env = { LOG_LEVEL = "info" }
#env_vars = ["ISSUES_TOKEN"]

# A server at an address:

#[mcp_servers.docs]
#url = "https://mcp.example.com/mcp"
#bearer_token_env_var = "DOCS_TOKEN"
#env_http_headers = { X-Team = "DOCS_TEAM" }
"##;

/// An MCP server the user wants in every CLI.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Server {
    pub name: String,
    pub kind: ServerKind,
}

impl Server {
    /// The variables its program gets, for a CLI that wants them by name with
    /// a value. `variable` is how it says that one comes from the user's own.
    pub fn env_with(&self, variable: fn(&str) -> String) -> Json {
        let ServerKind::Program { env, env_vars, .. } = &self.kind else {
            return Json::Object(Map::new());
        };
        let fixed = env
            .iter()
            .map(|(name, value)| (name.clone(), value.clone()));
        let from_outside = env_vars.iter().map(|name| (name.clone(), variable(name)));
        fixed.chain(from_outside).collect()
    }

    /// The same for the headers for its address.
    pub fn headers_with(&self, variable: fn(&str) -> String) -> Json {
        let ServerKind::Address {
            bearer_token_env_var,
            env_http_headers,
            ..
        } = &self.kind
        else {
            return Json::Object(Map::new());
        };
        let token = bearer_token_env_var.iter();
        let token = token.map(|name| {
            let value = format!("Bearer {}", variable(name));
            ("Authorization".to_owned(), value)
        });
        let others = env_http_headers.iter();
        let others = others.map(|(header, name)| (header.clone(), variable(name)));
        token.chain(others).collect()
    }
}

/// Never holds a key, only the names of variables that have one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ServerKind {
    /// A program the CLI starts.
    Program {
        command: String,
        args: Vec<String>,
        env: BTreeMap<String, String>,
        /// Variables it gets from the user's own environment.
        env_vars: Vec<String>,
    },
    Address {
        url: String,
        /// The variable with the token for `Authorization: Bearer`.
        bearer_token_env_var: Option<String>,
        /// Header -> the variable with its value.
        env_http_headers: BTreeMap<String, String>,
    },
}

/// What is wrong with the file, or with one server in it.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Problem {
    pub server: Option<String>,
    pub reason: String,
}

type Result<T> = std::result::Result<T, String>;

/// The servers in `text`, by name.
pub(super) fn parse(text: &str) -> std::result::Result<Vec<Server>, Problem> {
    let whole = |reason: String| Problem {
        server: None,
        reason,
    };
    let mut table: Table = text.parse().map_err(|err: toml::de::Error| {
        let before = &text[..err.span().map_or(0, |at| at.start.min(text.len()))];
        let line = before.matches('\n').count() + 1;
        whole(format!("line {line} isn't valid TOML: {}", err.message()))
    })?;
    let servers = table.remove(SERVERS);
    if let Some(key) = table.keys().next() {
        return Err(whole(format!(
            "it has {key:?}, but a server goes under `[{SERVERS}.<name>]`"
        )));
    }
    let servers = match servers {
        None => return Ok(Vec::new()),
        Some(Value::Table(servers)) => servers,
        Some(_) => return Err(whole(format!("{SERVERS:?} has to be a table"))),
    };
    let one = |(name, value): (String, Value)| {
        let server = match value {
            Value::Table(table) => server(&name, &table),
            _ => Err(format!("it goes under `[{SERVERS}.{name}]`")),
        };
        server.map_err(|reason| Problem {
            server: Some(name),
            reason,
        })
    };
    servers.into_iter().map(one).collect()
}

fn server(name: &str, table: &Table) -> Result<Server> {
    check_name(name)?;
    let (kind, known) = match (text(table, "command")?, text(table, "url")?) {
        (Some(command), None) => (program(command, table)?, &PROGRAM[..]),
        (None, Some(url)) => (address(url, table)?, &ADDRESS[..]),
        (Some(_), Some(_)) => return Err("it has a `command` and a `url`: take one out".into()),
        (None, None) => return Err("it needs a `command` or a `url`".into()),
    };
    match table.keys().find(|key| !known.contains(&key.as_str())) {
        Some(key) => Err(format!(
            "{key:?} isn't something it can have. With `{}` that is `{}`",
            known[0],
            known[1..].join("`, `")
        )),
        None => Ok(Server {
            name: name.to_owned(),
            kind,
        }),
    }
}

fn check_name(name: &str) -> Result<()> {
    let plain = |c: char| c.is_ascii_alphanumeric() || c == '-';
    if !name.chars().all(plain) || !name.starts_with(|c: char| c.is_ascii_alphanumeric()) {
        return Err("a name has only letters, digits and `-`, and no `-` at its start".into());
    }
    let owner = adapters::all().into_iter().find(|adapter| {
        let mut reserved = adapter.reserved_server_names().iter();
        reserved.any(|reserved| reserved.eq_ignore_ascii_case(name))
    });
    match owner {
        Some(tool) => Err(format!(
            "{} keeps this name for itself",
            tool.display_name()
        )),
        None => Ok(()),
    }
}

fn program(command: String, table: &Table) -> Result<ServerKind> {
    let args = texts(table, "args")?;
    let env = pairs(table, "env")?;
    let env_vars = texts(table, "env_vars")?;
    if command.trim().is_empty() {
        return Err("`command` is empty".into());
    }
    let secret = |(name, value): &(&String, &String)| secrets::in_variable(name, value);
    if let Some((name, _)) = env.iter().find(secret) {
        return Err(format!(
            "{name:?} in `env` looks like a key, token or password. Take it out there, and put \
             its name in `env_vars`"
        ));
    }
    env.keys().try_for_each(|name| variable("env", name))?;
    env_vars
        .iter()
        .try_for_each(|name| variable("env_vars", name))?;
    // As the program would get them: what a line of the file looks like was
    // checked before.
    let is_secret = |text: &String| secrets::has_login(text) || secrets::find(text).is_some();
    let mut values = args.iter().chain(env.values()).chain([&command]);
    let found = values.any(is_secret) || secrets::in_args(&args);
    drop(values);
    if found {
        return Err(
            "its `command`, `args` or `env` have something that looks like a key, token or \
             password. Take it out, and name its variable in `env_vars` instead"
                .into(),
        );
    }
    Ok(ServerKind::Program {
        command,
        args,
        env,
        env_vars,
    })
}

fn address(url: String, table: &Table) -> Result<ServerKind> {
    let bearer_token_env_var = text(table, "bearer_token_env_var")?;
    let env_http_headers = pairs(table, "env_http_headers")?;
    let host = ["https://", "http://"]
        .iter()
        .find_map(|start| url.strip_prefix(start));
    let has_host = host.is_some_and(|host| host.starts_with(|c: char| c != '/'));
    if !has_host || url.contains(|c: char| c.is_whitespace() || c.is_control()) {
        return Err("`url` has to be an address with https:// or http://".into());
    }
    let login = host.and_then(|host| host.split(['/', '?', '#']).next());
    let login = login.is_some_and(|host| host.contains('@'));
    if login || secrets::in_query(&url) {
        return Err(
            "its `url` has something that looks like a key, token or password. Take it out, and \
             name its variable in `bearer_token_env_var` or `env_http_headers` instead"
                .into(),
        );
    }
    if let Some(name) = &bearer_token_env_var {
        variable("bearer_token_env_var", name)?;
    }
    for (header, name) in &env_http_headers {
        if header.is_empty()
            || !header
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-')
        {
            return Err("`env_http_headers` has something that isn't the name of a header".into());
        }
        variable("env_http_headers", name)?;
    }
    Ok(ServerKind::Address {
        url,
        bearer_token_env_var,
        env_http_headers,
    })
}

/// It isn't quoted: someone may have put the key itself there.
fn variable(key: &str, name: &str) -> Result<()> {
    if secrets::is_variable(name) {
        Ok(())
    } else {
        Err(format!(
            "`{key}` has something that isn't the name of an environment variable"
        ))
    }
}

fn text(table: &Table, key: &str) -> Result<Option<String>> {
    match table.get(key) {
        None => Ok(None),
        Some(Value::String(text)) => Ok(Some(text.clone())),
        Some(_) => Err(format!("`{key}` has to be a text in quotes")),
    }
}

fn texts(table: &Table, key: &str) -> Result<Vec<String>> {
    let wrong = || format!("`{key}` has to be a list of texts, such as [\"a\", \"b\"]");
    match table.get(key) {
        None => Ok(Vec::new()),
        Some(Value::Array(all)) => all
            .iter()
            .map(|one| one.as_str().map(str::to_owned).ok_or_else(wrong))
            .collect(),
        Some(_) => Err(wrong()),
    }
}

fn pairs(table: &Table, key: &str) -> Result<BTreeMap<String, String>> {
    let wrong = || format!("`{key}` has to be names with texts, such as {{ A = \"b\" }}");
    match table.get(key) {
        None => Ok(BTreeMap::new()),
        Some(Value::Table(all)) => all
            .iter()
            .map(|(name, one)| {
                let text = one.as_str().ok_or_else(wrong)?;
                Ok((name.clone(), text.to_owned()))
            })
            .collect(),
        Some(_) => Err(wrong()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn problem(text: &str) -> String {
        let problem = parse(text).unwrap_err();
        let server = problem.server.unwrap_or_default();
        format!("{server}: {}", problem.reason)
    }

    fn program(command: &str) -> ServerKind {
        ServerKind::Program {
            command: command.to_owned(),
            args: Vec::new(),
            env: BTreeMap::new(),
            env_vars: Vec::new(),
        }
    }

    #[test]
    fn a_server_is_a_program_or_an_address() {
        let text = r#"
            [mcp_servers.web]
            url = "https://x.example/mcp"
            bearer_token_env_var = "WEB_TOKEN"
            env_http_headers = { X-Team = "TEAM" }

            [mcp_servers.files]
            command = "npx"
            args = ["-y", "files mcp"]
            env_vars = ["FILES_TOKEN"]
            [mcp_servers.files.env]
            LEVEL = "info"
        "#;
        let one = |key: &str, value: &str| BTreeMap::from([(key.to_owned(), value.to_owned())]);
        let files = Server {
            name: "files".to_owned(),
            kind: ServerKind::Program {
                command: "npx".to_owned(),
                args: vec!["-y".to_owned(), "files mcp".to_owned()],
                env: one("LEVEL", "info"),
                env_vars: vec!["FILES_TOKEN".to_owned()],
            },
        };
        let web = Server {
            name: "web".to_owned(),
            kind: ServerKind::Address {
                url: "https://x.example/mcp".to_owned(),
                bearer_token_env_var: Some("WEB_TOKEN".to_owned()),
                env_http_headers: one("X-Team", "TEAM"),
            },
        };
        assert_eq!(parse(text), Ok(vec![files, web]));
        assert_eq!(parse(""), Ok(Vec::new()));
        assert_eq!(parse("[mcp_servers]\n"), Ok(Vec::new()));
    }

    #[test]
    fn the_example_works_once_the_signs_are_taken_away() {
        assert_eq!(parse(TEMPLATE), Ok(Vec::new()));
        let example: String = TEMPLATE
            .lines()
            .map(|line| match line.strip_prefix('#') {
                Some(text) if !text.starts_with(' ') => format!("{text}\n"),
                _ => format!("{line}\n"),
            })
            .collect();
        let names: Vec<String> = parse(&example)
            .unwrap()
            .into_iter()
            .map(|server| server.name)
            .collect();
        assert_eq!(names, ["docs", "issues"]);
    }

    #[test]
    fn what_a_server_cannot_have_is_refused_with_its_name_and_the_key() {
        for (text, parts) in [
            ("a = 1", &["\"a\"", "mcp_servers"][..]),
            ("[mcp_servers]\nx = 1", &["x: ", "[mcp_servers.x]"]),
            ("mcp_servers = 1", &["table"]),
            ("[mcp_servers.x]", &["x: ", "`command` or a `url`"]),
            (
                "[mcp_servers.x]\ncommand = 'a'\nurl = 'https://a.b'",
                &["x: ", "`command` and a `url`"],
            ),
            (
                "[mcp_servers.x]\ncommand = 'a'\ntimeout = 3",
                &["x: ", "\"timeout\"", "env_vars"],
            ),
            (
                "[mcp_servers.x]\nurl = 'https://a.b'\nargs = []",
                &["x: ", "\"args\"", "env_http_headers"],
            ),
            ("[mcp_servers.x]\ncommand = ' '", &["x: ", "`command`"]),
            ("[mcp_servers.x]\ncommand = ['a']", &["x: ", "`command`"]),
            (
                "[mcp_servers.x]\ncommand = 'a'\nargs = '-y'",
                &["x: ", "`args`"],
            ),
            (
                "[mcp_servers.x]\ncommand = 'a'\nenv = { A = 1 }",
                &["x: ", "`env`"],
            ),
            ("[mcp_servers.x]\nurl = 'a.b'", &["x: ", "`url`"]),
            ("[mcp_servers.x]\nurl = 'file:///a'", &["x: ", "`url`"]),
            ("[mcp_servers.x]\nurl = 'https:// a'", &["x: ", "`url`"]),
            ("\n[mcp_servers.x\n", &["line 2"]),
        ] {
            let message = problem(text);
            for part in parts {
                assert!(message.contains(part), "no {part:?} in {message:?}");
            }
        }
    }

    #[test]
    fn a_name_has_letters_digits_and_dashes_and_is_no_clis_own() {
        for name in ["github", "a-1", "2x"] {
            let text = format!("[mcp_servers.{name}]\ncommand = 'a'");
            assert_eq!(parse(&text).unwrap()[0].kind, program("a"));
        }
        for name in ["a_b", "'a b'", "'a.b'", "-a", "''", "'é'"] {
            let message = problem(&format!("[mcp_servers.{name}]\ncommand = 'a'"));
            assert!(message.contains("letters, digits"), "{name}: {message}");
        }
        for name in ["workspace", "Computer-Use"] {
            let message = problem(&format!("[mcp_servers.{name}]\ncommand = 'a'"));
            assert!(message.contains("Claude Code keeps"), "{message}");
        }
    }

    #[test]
    fn a_key_is_refused_wherever_it_is_without_showing_it() {
        for (text, instead) in [
            (
                "command = 'a'\nenv = { GITHUB_TOKEN = 'hunter' }",
                "env_vars",
            ),
            (
                "command = 'a'\nenv = { DB_PASSWORD = '$HUNTER' }",
                "env_vars",
            ),
            (
                "command = 'a'\nenv = { DB = 'postgres://bob:hunter@db/x' }",
                "env_vars",
            ),
            ("command = 'a'\nargs = ['--api-key', 'hunter']", "env_vars"),
            ("command = 'a'\nargs = ['--api-key=hunter']", "env_vars"),
            (
                "command = 'a'\nargs = ['https://bob:hunter@x.example']",
                "env_vars",
            ),
            (
                "command = 'a'\nenv = { API_KEY_PROD = 'hunter', LEVEL = '1' }",
                "env_vars",
            ),
            (
                r#"command = 'a'
                   args = ["--config", "{\"apiKey\": \"hunter2hunter2\"}"]"#,
                "env_vars",
            ),
            (
                "command = 'a'\nargs = ['--password', '$hunter99x']",
                "env_vars",
            ),
            (
                "command = 'a'\nargs = ['--password', '%hunter']",
                "env_vars",
            ),
            ("command = 'a'\nenv = { KEY = 'hunter' }", "env_vars"),
            (
                "command = 'a'\nenv = { DB_PASSWORD = '123456' }",
                "env_vars",
            ),
            ("command = 'a'\nenv = { AUTH = 'hunter' }", "env_vars"),
            (
                "command = 'docker'\nargs = ['run', '-e', 'API_KEY=hunter']",
                "env_vars",
            ),
            (
                "command = 'docker'\nargs = ['run', '--env=KEY=hunter']",
                "env_vars",
            ),
            (
                "command = 'a'\nargs = ['--header', 'Authorization: Bearer hunter']",
                "env_vars",
            ),
            ("command = 'a'\nenv_vars = ['hunter2hunter2']", "variable"),
            (
                "url = 'https://x.example'\nbearer_token_env_var = 'hunter2hunter2'",
                "variable",
            ),
            (
                "url = 'https://x.example'\nenv_http_headers = { X = 'ABCHUNTER1234567890ABC' }",
                "variable",
            ),
            ("command = 'a'\nenv_vars = ['hunter+/=']", "variable"),
            ("url = 'https://bob:hunter@x.example/mcp'", "bearer_token"),
            ("url = 'https://hunter@x.example/mcp'", "bearer_token"),
            (
                "url = 'https://x.example/mcp?a=b&token=hunter'",
                "bearer_token",
            ),
            (
                "url = 'https://x.example'\nbearer_token_env_var = 'hunter 2'",
                "variable",
            ),
            (
                "url = 'https://x.example'\nenv_http_headers = { X-Key = '${HUNTER}' }",
                "variable",
            ),
        ] {
            let message = problem(&format!("[mcp_servers.x]\n{text}"));
            assert!(message.contains(instead), "{message}");
            assert!(!message.to_lowercase().contains("hunter"), "{message}");
        }
    }

    #[test]
    fn a_variable_and_words_about_keys_are_fine() {
        for text in [
            "command = 'a'\nargs = ['--api-key', '$KEY']",
            "command = 'a'\nargs = ['--header', 'Authorization: Bearer ${KEY}']",
            "command = 'a'\nargs = ['--auth-provider', 'google', '--token', '--verbose']",
            "command = 'a'\nenv = { AUTH_URL = 'https://x.example/v2', MAX_TOKENS = '10' }",
            "command = 'npx'\nargs = ['-y', '@scope/token-counter@1.2.3']",
            "command = 'docker'\nargs = ['run', '-e', 'API_KEY', '-e', 'API_KEY=$KEY', '--sort=key:id']",
            "command = 'a'\nargs = ['--key', 'C:/certs/a.key', '--tls-key', 'certs/b.pem']",
            "command = 'a'\nargs = ['--token', '%MY_TOKEN%', '--key=${KEY:-none}']",
            "command = 'a'\nenv = { USE_AUTH = 'true', OAUTH_PORT = '3000' }",
            "command = 'a'\nenv_vars = ['PATH2', 'DOCS_KEY_2', 'my_token_2026', 'DOCSKEY2']",
            "url = 'http://localhost:3000/@scope/mcp?team=token'",
        ] {
            let text = format!("[mcp_servers.x]\n{text}");
            assert!(parse(&text).is_ok(), "{}", problem(&text));
        }
    }
}
