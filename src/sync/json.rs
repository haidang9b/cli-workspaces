//! MCP servers in a JSON settings file. A change replaces the bytes of the
//! servers it's about and nothing else: spaces, order and line endings stay.

use std::ops::Range;

use serde::Serialize;
use serde_json::Value;
use serde_json::ser::{PrettyFormatter, Serializer};

use super::memory::Servers;

const BOM: &str = "\u{feff}";

type Result<T> = std::result::Result<T, String>;

/// One `"name": value` of an object.
struct Member {
    name: String,
    /// Where its name starts.
    start: usize,
    value: Range<usize>,
}

/// The servers under `key`. The error never quotes a value.
pub(super) fn servers(text: &str, key: &str) -> Result<Servers> {
    let text = text.trim_start_matches(BOM);
    let Some((_, at)) = find_servers(text, key)? else {
        return Ok(Servers::new());
    };
    let mut servers = Servers::new();
    for member in members(text, at) {
        let value = serde_json::from_str(&text[member.value]).map_err(|_| broken(None))?;
        if servers.insert(member.name.clone(), value).is_some() {
            return Err(format!("{:?} is there twice", member.name));
        }
    }
    Ok(servers)
}

/// `text` with the server `name` under `key` as `entry`, or without it.
pub(super) fn put(text: &str, key: &str, name: &str, entry: Option<&Value>) -> Result<String> {
    let body = text.trim_start_matches(BOM);
    let bom = &text[..text.len() - body.len()];
    let body = if body.trim().is_empty() { "{}\n" } else { body };
    let there = find_servers(body, key)?; // refuses what isn't valid JSON
    let style = Style::of(body);
    let changed = match (there, entry) {
        (None, None) => body.to_owned(),
        (None, Some(entry)) => {
            let servers = Value::from_iter([(name, entry.clone())]);
            style.insert(body, top(body), true, key, &servers)
        }
        (Some((on_own_line, at)), entry) => {
            let all = members(body, at.clone());
            match (all.iter().position(|member| member.name == name), entry) {
                (None, None) => body.to_owned(),
                (None, Some(entry)) => style.insert(body, at, on_own_line, name, entry),
                (Some(index), Some(entry)) => {
                    let member = &all[index];
                    let new = style.value(entry, indent_before(body, member.start));
                    replace(body, member.value.clone(), &new)
                }
                (Some(index), None) => replace(body, whole(&all, index, &at), ""),
            }
        }
    };
    Ok([bom, &changed].concat())
}

/// A server on one line, to show it.
pub(super) fn line(name: &str, entry: &Value) -> String {
    format!("{}: {entry}", Value::from(name))
}

/// Where the object with the servers is, and whether it begins on a line of its own.
fn find_servers(text: &str, key: &str) -> Result<Option<(bool, Range<usize>)>> {
    if text.trim().is_empty() {
        return Ok(None);
    }
    let all: Value = serde_json::from_str(text).map_err(|err| broken(Some(err.line())))?;
    if !all.is_object() {
        return Err("it isn't a JSON object".to_owned());
    }
    let mut found = members(text, top(text))
        .into_iter()
        .filter(|member| member.name == key);
    let Some(member) = found.next() else {
        return Ok(None);
    };
    if found.next().is_some() {
        return Err(format!("{key:?} is there twice"));
    }
    if !text[member.value.clone()].starts_with('{') {
        return Err(format!("{key:?} isn't an object"));
    }
    let on_own_line = indent_before(text, member.start).is_some();
    Ok(Some((on_own_line, member.value)))
}

fn broken(line: Option<usize>) -> String {
    let at = line.map_or(String::new(), |line| format!(", see line {line}"));
    format!("it has comments, or isn't valid JSON{at}")
}

/// How the file is written.
struct Style {
    indent: String,
    newline: &'static str,
}

impl Style {
    fn of(text: &str) -> Self {
        let first = members(text, top(text)).into_iter().next();
        let indent = first.and_then(|member| indent_before(text, member.start));
        Self {
            indent: match indent {
                Some(indent) if !indent.is_empty() => indent.to_owned(),
                _ => "  ".to_owned(),
            },
            newline: if text.contains("\r\n") { "\r\n" } else { "\n" },
        }
    }

    /// `value` in a line that starts with `indent`. `None`: it all goes in one line.
    fn value(&self, value: &Value, indent: Option<&str>) -> String {
        let Some(indent) = indent else {
            return value.to_string();
        };
        let mut pretty = Vec::new();
        let formatter = PrettyFormatter::with_indent(self.indent.as_bytes());
        let written = value.serialize(&mut Serializer::with_formatter(&mut pretty, formatter));
        match (written, String::from_utf8(pretty)) {
            // No text in JSON has a line break of its own.
            (Ok(()), Ok(pretty)) => pretty.replace('\n', &format!("{}{indent}", self.newline)),
            _ => value.to_string(),
        }
    }

    /// Put a new member at the end of the object at `at`. `on_own_line`:
    /// whether that object does, when it's still empty.
    fn insert(
        &self,
        text: &str,
        at: Range<usize>,
        on_own_line: bool,
        name: &str,
        value: &Value,
    ) -> String {
        let name = Value::from(name);
        let member = |indent| format!("{name}: {}", self.value(value, indent));
        let newline = self.newline;
        match members(text, at.clone()).last() {
            Some(last) => {
                let end = last.value.end..last.value.end;
                let new = match indent_before(text, last.start) {
                    Some(indent) => format!(",{newline}{indent}{}", member(Some(indent))),
                    None => format!(", {}", member(None)),
                };
                replace(text, end, &new)
            }
            None if on_own_line => {
                let line = text[..at.start].rfind('\n').map_or(0, |end| end + 1);
                let line = &text[line..];
                let outer = &line[..line.len() - line.trim_start_matches(SPACES).len()];
                let inner = format!("{outer}{}", self.indent);
                let member = member(Some(&inner));
                replace(
                    text,
                    at,
                    &format!("{{{newline}{inner}{member}{newline}{outer}}}"),
                )
            }
            None => replace(text, at, &format!("{{{}}}", member(None))),
        }
    }
}

const SPACES: [char; 2] = [' ', '\t'];

/// The spaces before what starts at `at`, when it's the first in its line.
fn indent_before(text: &str, at: usize) -> Option<&str> {
    let before = &text[..at];
    let end = before.trim_end_matches(SPACES);
    end.ends_with('\n').then(|| &before[end.len()..])
}

fn replace(text: &str, at: Range<usize>, new: &str) -> String {
    [&text[..at.start], new, &text[at.end..]].concat()
}

/// A member with the comma that goes with it. The last one of all takes the
/// space around it along.
fn whole(all: &[Member], index: usize, object: &Range<usize>) -> Range<usize> {
    let member = &all[index];
    match (index.checked_sub(1), all.get(index + 1)) {
        (Some(before), _) => all[before].value.end..member.value.end,
        (None, Some(next)) => member.start..next.start,
        (None, None) => object.start + 1..object.end - 1,
    }
}

/// Where the outermost object is.
fn top(text: &str) -> Range<usize> {
    let start = skip_space(text.as_bytes(), 0);
    start..text.trim_end().len()
}

/// What is in the object at `at`. `text` was already found to be valid JSON.
fn members(text: &str, at: Range<usize>) -> Vec<Member> {
    let bytes = &text.as_bytes()[..at.end];
    let mut all = Vec::new();
    let mut next = skip_space(bytes, at.start + 1);
    while bytes.get(next) == Some(&b'"') {
        let start = next;
        let name = skip_value(bytes, start);
        // Over the `:` and the space around it.
        let value = skip_space(bytes, skip_space(bytes, name) + 1);
        let end = skip_value(bytes, value);
        all.push(Member {
            name: serde_json::from_str(&text[start..name]).unwrap_or_default(),
            start,
            value: value..end,
        });
        // Over the `,`, if there is one.
        next = skip_space(bytes, skip_space(bytes, end) + 1);
    }
    all
}

fn skip_space(bytes: &[u8], from: usize) -> usize {
    let rest = bytes.get(from..).unwrap_or_default();
    let space = rest.iter().take_while(|byte| byte.is_ascii_whitespace());
    from + space.count()
}

/// Where the value that starts at `from` ends.
fn skip_value(bytes: &[u8], from: usize) -> usize {
    let (mut at, mut depth) = (from, 0);
    while let Some(byte) = bytes.get(at) {
        match byte {
            b'"' => {
                at += 1;
                while bytes.get(at).is_some_and(|byte| *byte != b'"') {
                    at += if bytes[at] == b'\\' { 2 } else { 1 };
                }
            }
            b'{' | b'[' => depth += 1,
            b'}' | b']' if depth > 0 => depth -= 1,
            // A number or a word ends where something else begins.
            b'}' | b']' | b',' | b' ' | b'\t' | b'\r' | b'\n' if depth == 0 => return at,
            _ => {
                at += 1;
                continue;
            }
        }
        at += 1;
        if depth == 0 {
            return at;
        }
    }
    at
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    const KEY: &str = "mcpServers";

    fn set(text: &str, name: &str, entry: &Value) -> String {
        put(text, KEY, name, Some(entry)).unwrap()
    }

    fn remove(text: &str, name: &str) -> String {
        put(text, KEY, name, None).unwrap()
    }

    #[test]
    fn a_server_is_written_the_way_the_file_is() {
        let entry = json!({"command": "npx", "args": ["-y"]});
        for (before, after) in [
            // No file, or nothing in it.
            (
                "",
                "{\n  \"mcpServers\": {\n    \"new\": {\n      \"command\": \"npx\",\n      \
                 \"args\": [\n        \"-y\"\n      ]\n    }\n  }\n}\n",
            ),
            // Four spaces, and none of ours yet.
            (
                "{\n    \"theme\": \"x\"\n}",
                "{\n    \"theme\": \"x\",\n    \"mcpServers\": {\n        \"new\": {\n            \
                 \"command\": \"npx\",\n            \"args\": [\n                \"-y\"\n            \
                 ]\n        }\n    }\n}",
            ),
            // Tabs and Windows line endings, next to one of the user's.
            (
                "{\r\n\t\"mcpServers\": {\r\n\t\t\"a\": {\"url\": \"x\"}\r\n\t},\r\n\t\"b\": 1\r\n}\r\n",
                "{\r\n\t\"mcpServers\": {\r\n\t\t\"a\": {\"url\": \"x\"},\r\n\t\t\"new\": {\r\n\t\t\t\
                 \"command\": \"npx\",\r\n\t\t\t\"args\": [\r\n\t\t\t\t\"-y\"\r\n\t\t\t]\r\n\t\t}\r\n\t},\
                 \r\n\t\"b\": 1\r\n}\r\n",
            ),
            // An empty object.
            (
                "{\n  \"mcpServers\": {\n  }\n}\n",
                "{\n  \"mcpServers\": {\n    \"new\": {\n      \"command\": \"npx\",\n      \
                 \"args\": [\n        \"-y\"\n      ]\n    }\n  }\n}\n",
            ),
            // All in one line.
            (
                "{\"mcpServers\":{},\"b\":[1,{\"c\":\"}\\\"\"}]}",
                "{\"mcpServers\":{\"new\": {\"command\":\"npx\",\"args\":[\"-y\"]}},\"b\":[1,{\"c\":\"}\\\"\"}]}",
            ),
            (
                "{\"b\": 1}",
                "{\"b\": 1, \"mcpServers\": {\"new\":{\"command\":\"npx\",\"args\":[\"-y\"]}}}",
            ),
        ] {
            assert_eq!(set(before, "new", &entry), after);
        }
    }

    #[test]
    fn a_server_that_goes_leaves_the_file_as_it_was() {
        let entry = json!({"command": "npx", "env": {"A": "{\"b\": \"}\"}"}});
        for before in [
            "{\n  \"mcpServers\": {\n    \"a\": {}\n  }\n}\n",
            "{\r\n\t\"mcpServers\" : {\r\n\t\t\"a\" : 1 ,\r\n\t\t\"b\": [ ]\r\n\t}\r\n}",
            "\u{feff}{\"mcpServers\":{\"a\":{}},\"x\":\"\\\\\"}",
            "{\"mcpServers\":{}}",
        ] {
            let with = set(before, "new", &entry);
            assert_eq!(servers(&with, KEY).unwrap()["new"], entry);
            assert_eq!(remove(&with, "new"), before);
            assert_eq!(remove(before, "not there"), before);
        }
        let first = "{\n  \"mcpServers\": {\n    \"ours\": {},\n    \"a\": 1\n  }\n}\n";
        let without = "{\n  \"mcpServers\": {\n    \"a\": 1\n  }\n}\n";
        assert_eq!(remove(first, "ours"), without);
        assert_eq!(remove("{\"theme\": 1}", "ours"), "{\"theme\": 1}");
        // What they were under stays: it may have been the user's.
        let with = set("{\"theme\": 1}", "ours", &entry);
        assert_eq!(remove(&with, "ours"), "{\"theme\": 1, \"mcpServers\": {}}");
    }

    #[test]
    fn a_changed_server_stays_where_it_is() {
        let before =
            "{\n  \"mcpServers\": {\n    \"ours\": {\"command\": \"old\"},\n    \"a\": 1\n  }\n}\n";
        assert_eq!(
            set(before, "ours", &json!({"command": "new"})),
            "{\n  \"mcpServers\": {\n    \"ours\": {\n      \"command\": \"new\"\n    },\n    \
             \"a\": 1\n  }\n}\n"
        );
        let line = "{\"mcpServers\": {\"ours\": {\"command\": \"old\"}, \"a\": 1}}";
        assert_eq!(
            set(line, "ours", &json!({"command": "new"})),
            "{\"mcpServers\": {\"ours\": {\"command\":\"new\"}, \"a\": 1}}"
        );
    }

    #[test]
    fn a_file_that_cannot_be_changed_safely_is_refused_without_quoting_it() {
        for (text, reason) in [
            ("{\n  // my hunter2\n  \"a\": 1\n}", "line 2"),
            ("{\"a\": \"hunter2\",}", "comments, or isn't valid JSON"),
            ("[\"hunter2\"]", "isn't a JSON object"),
            ("{\"mcpServers\": \"hunter2\"}", "isn't an object"),
            ("{\"mcpServers\": {}, \"mcpServers\": {}}", "twice"),
            ("{\"mcpServers\": {\"a\": 1, \"\\u0061\": 2}}", "twice"),
        ] {
            let err = servers(text, KEY).unwrap_err();
            assert!(err.contains(reason), "{err}");
            assert!(!err.contains("hunter2"), "{err}");
        }
        for broken in ["{ // x\n}", "{\"a", "[", "{\"a\": {"] {
            assert!(put(broken, KEY, "a", Some(&json!({}))).is_err());
        }
        assert_eq!(servers("", KEY), Ok(Servers::new()));
        assert_eq!(servers("{}", KEY), Ok(Servers::new()));
    }

    #[test]
    fn a_server_is_shown_in_one_line() {
        assert_eq!(
            line("docs", &json!({"httpUrl": "https://x.example/mcp"})),
            r#""docs": {"httpUrl":"https://x.example/mcp"}"#
        );
    }
}
