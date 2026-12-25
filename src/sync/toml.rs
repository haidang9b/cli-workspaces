//! MCP servers in a TOML settings file. `toml_edit` says where a server is; the
//! text is cut by hand, because writing it back with `toml_edit` would change
//! line endings and a missing last one in the user's part.

use std::ops::Range;

use serde_json::{Value, json};
use toml_edit::{Document, Item, Key, Table};

use super::memory::Servers;

const BOM: &str = "\u{feff}";

type Result<T> = std::result::Result<T, String>;

/// The servers under `key`. The error never quotes the file.
pub(super) fn servers(text: &str, key: &str) -> Result<Servers> {
    match &parse(text)?[key] {
        Value::Null => Ok(Servers::new()),
        Value::Object(servers) => Ok(servers.clone().into_iter().collect()),
        _ => Err(format!("{key:?} isn't a table")),
    }
}

/// `text` with the server `name` under `key` as `entry`, or without it.
pub(super) fn put(text: &str, key: &str, name: &str, entry: Option<&Value>) -> Result<String> {
    let mut wanted = parse(text)?;
    let body = text.trim_start_matches(BOM);
    let bom = &text[..text.len() - body.len()];
    let newline = if body.contains("\r\n") { "\r\n" } else { "\n" };
    let there = blocks(body, key, name)?;
    let new = entry.map(|entry| block(key, name, entry, newline));

    // Comparing what it means doesn't see a comment, but the user would miss it.
    let hashes = |text: &str| text.matches('#').count();
    let expected = hashes(&block(key, name, &wanted[key][name], newline));
    let found: usize = there.iter().map(|at| hashes(&body[at.clone()])).sum();
    if !there.is_empty() && found != expected {
        return Err(format!(
            "the server {name:?} there has a comment in it, which would get lost. Take the \
             comment out, or change the server by hand"
        ));
    }

    // Those with nothing between them are one piece.
    let mut pieces: Vec<Range<usize>> = Vec::new();
    for at in &there {
        match pieces.last_mut() {
            Some(last) if body[last.end..at.start].trim().is_empty() => last.end = at.end,
            _ => pieces.push(at.clone()),
        }
    }
    let mut changed = body.to_owned();
    // From the end, so that the places before stay right.
    for (index, at) in pieces.iter().enumerate().rev() {
        match &new {
            Some(new) if index == 0 => changed.replace_range(at.clone(), new),
            _ => changed.replace_range(with_gap(body, at), ""),
        }
    }
    if let (Some(new), true) = (&new, there.is_empty()) {
        if !changed.is_empty() && !changed.ends_with('\n') {
            changed += newline;
        }
        if !changed.is_empty() {
            changed += newline;
        }
        changed += new;
    }

    // Cutting text is only right if nothing else means something else now.
    match entry {
        Some(entry) => wanted[key][name] = entry.clone(),
        None => {
            if let Some(servers) = wanted[key].as_object_mut() {
                servers.remove(name);
            }
        }
    }
    let is_empty = |value: &Value| value.as_object().is_some_and(|all| all.is_empty());
    let same = |now: Value| {
        let rest = |mut all: Value| {
            if all[key].is_null() || is_empty(&all[key]) {
                all[key] = json!({});
            }
            all
        };
        rest(now) == rest(wanted)
    };
    if !parse(&changed).is_ok_and(same) {
        let what = match entry {
            None => "Take out",
            Some(_) if there.is_empty() => "Add",
            Some(_) => "Change",
        };
        return Err(format!(
            "its {key:?} is written in a way that config sync can't change. {what} the server \
             {name:?} by hand"
        ));
    }
    Ok([bom, &changed].concat())
}

/// A server on one line, to show it.
pub(super) fn line(key: &str, name: &str, entry: &Value) -> String {
    format!("{key}.{} = {}", Key::new(name), inline(entry))
}

/// The whole file as JSON, to compare it.
fn parse(text: &str) -> Result<Value> {
    let text = text.trim_start_matches(BOM);
    let broken = |line: Option<usize>| {
        let at = line.map_or(String::new(), |line| format!(", see line {line}"));
        format!("it isn't valid TOML{at}")
    };
    let table: toml::Table = text.parse().map_err(|err: toml::de::Error| {
        let before = err.span().and_then(|at| text.get(..at.start));
        broken(before.map(|before| before.matches('\n').count() + 1))
    })?;
    serde_json::to_value(table).map_err(|_| broken(None))
}

/// Where the server `name` is: its own table, and those inside it.
fn blocks(text: &str, key: &str, name: &str) -> Result<Vec<Range<usize>>> {
    let document = Document::parse(text).map_err(|_| "it isn't valid TOML".to_owned())?;
    let server = document.get(key).and_then(|servers| servers.get(name));
    let mut all = Vec::new();
    match server {
        None => {}
        Some(Item::Table(table)) if add_blocks(text, table, &mut all) => {}
        Some(_) => {
            return Err(format!(
                "the server {name:?} there isn't in a table of its own. Take it out by hand"
            ));
        }
    }
    all.sort_by_key(|at: &Range<usize>| at.start);
    Ok(all)
}

/// The lines of `table`, and of each table in it. `false`: it has no header.
fn add_blocks(text: &str, table: &Table, all: &mut Vec<Range<usize>>) -> bool {
    let header = match table.span() {
        Some(at) if !table.is_dotted() && !table.is_implicit() => at,
        _ => return false,
    };
    let mut end = header.end;
    for (_, item) in table.iter() {
        match item {
            Item::Table(inner) => {
                if !add_blocks(text, inner, all) {
                    return false;
                }
            }
            item => end = end.max(item.span().map_or(0, |at| at.end)),
        }
    }
    let start = text[..header.start].rfind('\n').map_or(0, |at| at + 1);
    let end = text[end..].find('\n').map_or(text.len(), |at| end + at + 1);
    all.push(start..end);
    true
}

/// With the empty line before it, or after it when it's the first of all.
fn with_gap(text: &str, at: &Range<usize>) -> Range<usize> {
    let before = &text[..at.start];
    for gap in ["\r\n", "\n"] {
        if before == gap || before.ends_with(&format!("\n{gap}")) {
            return at.start - gap.len()..at.end;
        }
        if before.is_empty() && text[at.end..].starts_with(gap) {
            return at.start..at.end + gap.len();
        }
    }
    at.clone()
}

/// The table of a server.
fn block(key: &str, name: &str, entry: &Value, newline: &str) -> String {
    let mut text = format!("[{key}.{}]{newline}", Key::new(name));
    for (name, value) in entry.as_object().into_iter().flatten() {
        text += &format!("{} = {}{newline}", Key::new(name), inline(value));
    }
    text
}

/// `value` in one line of TOML.
fn inline(value: &Value) -> String {
    match value {
        Value::Object(all) => {
            let all: Vec<String> = all
                .iter()
                .map(|(name, value)| format!("{} = {}", Key::new(name), inline(value)))
                .collect();
            format!("{{ {} }}", all.join(", "))
        }
        Value::Array(all) => {
            let all: Vec<String> = all.iter().map(inline).collect();
            format!("[{}]", all.join(", "))
        }
        Value::String(text) => toml_edit::Value::from(text.as_str()).to_string(),
        // A server has nothing else.
        other => other.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const KEY: &str = "mcp_servers";

    fn entry() -> Value {
        json!({"command": "npx", "args": ["-y", "a \"b\""], "env": {"A": "C:\\x"}})
    }

    const OURS: &str = "[mcp_servers.ours]\ncommand = \"npx\"\nargs = [\"-y\", 'a \"b\"']\n\
                        env = { A = 'C:\\x' }\n";

    #[test]
    fn a_new_server_goes_to_the_end_and_everything_else_stays() {
        for (before, after) in [
            ("", OURS.to_owned()),
            ("# mine\n", format!("# mine\n\n{OURS}")),
            ("a = 1", format!("a = 1\n\n{OURS}")),
            (
                "\u{feff}# mine\r\nmodel = 'x' # why\r\n\r\n[mcp_servers.mine]\r\ncommand='a'\r\n",
                format!(
                    "\u{feff}# mine\r\nmodel = 'x' # why\r\n\r\n[mcp_servers.mine]\r\n\
                     command='a'\r\n\r\n{}",
                    OURS.replace('\n', "\r\n")
                ),
            ),
        ] {
            let with = put(before, KEY, "ours", Some(&entry())).unwrap();
            assert_eq!(with, after);
            assert_eq!(servers(&with, KEY).unwrap()["ours"], entry());
            let mut without = put(&with, KEY, "ours", None).unwrap();
            if !before.ends_with('\n') && !before.is_empty() {
                assert_eq!(without.pop(), Some('\n'));
            }
            assert_eq!(without, before);
        }
    }

    #[test]
    fn a_server_in_the_middle_changes_where_it_is_and_goes_alone() {
        let before = "a = 1\n\n# about ours\n[mcp_servers.ours]\ncommand = 'old'\nargs = [\n  'x',\n]\n\n\
                      # about z\n[z]\nb = 1";
        let after = format!("a = 1\n\n# about ours\n{OURS}\n# about z\n[z]\nb = 1");
        assert_eq!(put(before, KEY, "ours", Some(&entry())), Ok(after));
        assert_eq!(
            put(before, KEY, "ours", None).as_deref(),
            Ok("a = 1\n\n# about ours\n\n# about z\n[z]\nb = 1")
        );
        // As Codex CLI may write it itself.
        let tables =
            "[mcp_servers.ours]\ncommand = 'old'\n\n[mcp_servers.ours.env]\nA = '1'\n\n[z]\n";
        assert_eq!(put(tables, KEY, "ours", None).as_deref(), Ok("[z]\n"));
        assert_eq!(
            put(tables, KEY, "ours", Some(&entry())),
            Ok(format!("{OURS}\n[z]\n"))
        );
        let next = "[mcp_servers.ours]\ncommand = 'old'\n[z]\n";
        assert_eq!(put(next, KEY, "ours", None).as_deref(), Ok("[z]\n"));
    }

    #[test]
    fn a_server_with_tables_of_its_own_goes_whatever_follows_it() {
        let tables = "[mcp_servers.ours]\ncommand = 'old'\n\n[mcp_servers.ours.env]\nA = '1'\n";
        for rest in ["", "## note\n[z]\n", "[z]\n"] {
            let text = format!("{tables}{rest}");
            assert_eq!(put(&text, KEY, "ours", None).as_deref(), Ok(rest));
            let changed = put(&text, KEY, "ours", Some(&entry()));
            assert_eq!(changed, Ok(format!("{OURS}{rest}")));
            let before = format!("a = 1\n\n{text}");
            let without = put(&before, KEY, "ours", None);
            assert_eq!(without, Ok(format!("a = 1\n{rest}")));
        }
    }

    #[test]
    fn a_comment_inside_a_server_is_never_lost() {
        let old = json!({"command": "a#b", "args": ["x"]});
        let ours = put("a = 1 # one\n", KEY, "ours", Some(&old)).unwrap();
        assert!(put(&ours, KEY, "ours", None).is_ok());
        for text in [
            ours.replace("]\ncommand", "] # mine\ncommand"),
            ours.replace("command", "# 2.x breaks\ncommand"),
            ours.replace("[\"x\"]", "[\n  \"x\", # why\n]"),
            format!("{} # last", ours.trim_end()),
        ] {
            assert_eq!(servers(&text, KEY).unwrap()["ours"], old);
            for entry in [Some(&entry()), None] {
                let err = put(&text, KEY, "ours", entry).unwrap_err();
                assert!(err.contains("\"ours\" there has a comment"), "{err}");
            }
        }
        // One around it stays where it is.
        let around = format!("{ours}# after\n");
        let without = put(&around, KEY, "ours", None);
        assert_eq!(without.as_deref(), Ok("a = 1 # one\n# after\n"));
    }

    #[test]
    fn a_file_that_cannot_be_changed_safely_is_refused_without_quoting_it() {
        for (text, reason) in [
            ("a = 1\nb = hunter2\n", "line 2"),
            ("a = 1\na = 'hunter2'\n", "valid TOML"),
            ("mcp_servers = 'hunter2'\n", "isn't a table"),
        ] {
            let err = servers(text, KEY).unwrap_err();
            assert!(err.contains(reason), "{err}");
            assert!(!err.contains("hunter2"), "{err}");
        }
        for text in [
            "mcp_servers = { ours = { command = 'hunter2' } }\n",
            "[mcp_servers]\nours = { command = 'hunter2' }\n",
            "mcp_servers.ours.command = 'hunter2'\n",
        ] {
            assert_eq!(servers(text, KEY).unwrap().len(), 1);
            for entry in [Some(&entry()), None] {
                let err = put(text, KEY, "ours", entry).unwrap_err();
                assert!(err.contains("by hand") && !err.contains("hunter2"), "{err}");
            }
        }
        let inline = "mcp_servers = { mine = { command = 'a' } }\n";
        let err = put(inline, KEY, "ours", Some(&entry())).unwrap_err();
        assert!(err.contains("Add the server \"ours\" by hand"), "{err}");
    }

    #[test]
    fn a_server_is_shown_in_one_line() {
        assert_eq!(
            line(KEY, "docs", &json!({"url": "https://x.example/mcp"})),
            "mcp_servers.docs = { url = \"https://x.example/mcp\" }"
        );
    }
}
