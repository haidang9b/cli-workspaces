//! Keys in a text that is meant to be read, such as instructions. Unlike a
//! command, it may talk about them: `--api-key`, `API_KEY=$KEY`, "the password
//! is in the vault". So a name alone is fine, and a value has to look like one.

use crate::config::looks_like_token;

/// What looks like a key, token or password in `line`: it, or its name.
pub(super) fn find(line: &str) -> Option<&str> {
    private_key(line)
        .or_else(|| token(line))
        .or_else(|| in_address(line))
        .or_else(|| named(line))
}

/// The first line of a private key file.
fn private_key(line: &str) -> Option<&str> {
    let key = &line[line.find("-----BEGIN")?..];
    key.contains("PRIVATE KEY").then_some(key)
}

/// `ghp_...` and the like, also in emphasis: `_ghp_..._`.
fn token(line: &str) -> Option<&str> {
    line.split(|c: char| !is_name(c) && c != '.')
        .map(|word| word.trim_matches(['_', '-', '.']))
        .find(|word| looks_like_token(word) && word.contains(|c: char| c.is_ascii_digit()))
}

/// `https://user:password@host`.
fn in_address(line: &str) -> Option<&str> {
    line.match_indices("://").find_map(|(at, _)| {
        let rest = &line[at + 3..];
        let host = rest.split(|c: char| c.is_whitespace() || "/?#\"'`<>".contains(c));
        let (login, _) = host.into_iter().next()?.rsplit_once('@')?;
        let (_, password) = login.split_once(':')?;
        looks_random(password).then_some(login)
    })
}

/// `NAME=value`, `name: value` or `"name": "value"`, with a name that says it's
/// a secret. Returns the name.
fn named(line: &str) -> Option<&str> {
    line.match_indices(['=', ':']).find_map(|(at, sign)| {
        let quotes = ['"', '\'', '`', '*', ' ', '\t'];
        let before = line[..at].trim_end_matches(quotes);
        let name = before.rsplit(|c: char| !is_name(c)).next()?;
        let after = line[at + sign.len()..].trim_start_matches(quotes);
        let value = ["Bearer ", "Basic "]
            .iter()
            .find_map(|scheme| after.strip_prefix(scheme))
            .unwrap_or(after);
        let end = |c: char| c.is_whitespace() || "\"'`,;)}".contains(c);
        let value = value.split(end).next()?;
        // A password of words only, as in a settings file: nothing around the `=`.
        let tight = sign == "=" && before.len() == at && line[at + 1..].starts_with(value);
        let words = tight && says_password(name) && value.len() >= 7 && starts_plain(value);
        (says_secret(name) && (looks_random(value) || words)).then_some(name)
    })
}

fn is_name(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_' || c == '-'
}

fn says_password(name: &str) -> bool {
    let upper = name.to_ascii_uppercase();
    ["PASSWORD", "PASSWD", "SECRET"]
        .iter()
        .any(|word| upper.contains(word))
}

/// Stricter than for a variable of a profile: `Author`, `TOKEN_COUNTER` and
/// `hotkey` are words like any other here.
fn says_secret(name: &str) -> bool {
    let name = name.trim_end_matches(|c: char| c.is_ascii_digit() || c == '_' || c == '-');
    let upper = name.to_ascii_uppercase().replace('-', "_");
    says_password(name)
        || name.ends_with("Key")
        || [
            "TOKEN",
            "_KEY",
            "APIKEY",
            "COOKIE",
            "CREDENTIAL",
            "CREDENTIALS",
            "AUTHORIZATION",
        ]
        .iter()
        .any(|end| upper.ends_with(end))
}

/// Not a variable (`$KEY`, `%KEY%`), a placeholder (`<yours>`) or a path.
fn starts_plain(value: &str) -> bool {
    value.starts_with(|c: char| c.is_ascii_alphanumeric()) && !value.contains("://")
}

/// Letters and digits together: not a number, and hardly a word.
fn looks_random(value: &str) -> bool {
    value.len() >= 7
        && starts_plain(value)
        && value.contains(|c: char| c.is_ascii_digit())
        && value.contains(|c: char| c.is_ascii_alphabetic())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_key_is_found_however_it_is_written() {
        for line in [
            "Use ghp_hunter2hunter2 for GitHub.",
            "(`sk-ant-hunter2hunter2`)",
            "https://x.example/?key=AIzaHunter2Hunter2",
            "_ghp_hunter2hunter2_ and __sk-ant-hunter2hunter2__",
            "export DEPLOY_TOKEN=hunter2hunter2",
            "db_password = \"hunter2x\"",
            "password: hunter2x",
            "- **Password:** hunter2x",
            "DEPLOY_TOKEN: a1b2c3d4e5f6",
            "  \"api_key\": \"a1b2c3d4e5f6\",",
            "{ stagingKey: 'a1b2c3d4e5f6' }",
            "Authorization: Bearer a1b2c3d4e5f6a7b8",
            "API_KEY='p@ssw0rd123'",
            "AWS_SECRET_ACCESS_KEY=wJalrXUtnFEMI/K7MDENG/bPxRfiCYEXAMPLEKEY",
            "DB_PASSWORD=correct-horse-battery",
            "https://bob:hunter2hunter2@git.example/x",
            "-----BEGIN RSA PRIVATE KEY-----",
        ] {
            assert!(find(line).is_some(), "missed: {line}");
        }
    }

    #[test]
    fn writing_about_keys_is_fine() {
        for line in [
            "Never commit an API key or a .env file.",
            "Set MAX_TOKENS=4096 and AUTH=true, and API_KEY=$MY_KEY or API_KEY=<yours>.",
            "Run it with --api-key only when asked. Look for sk- and ghp_ in diffs.",
            "AUTH_URL=https://login.example/v2, risk-assessment-2026.",
            "Start it with --auth-provider=oauth2-proxy and TOKEN_COUNTER=cl100k_base.",
            "Author: john2026. Auth: OAuth2.1. Tokenizer: cl100k_base.",
            "The kernel calls it sk_buff_head.",
            "type Login = { password: string, token: string }",
            "password: ${DB_PASSWORD_2}, token: %TOKEN_2026%, API_KEY=your-key-here",
            "The token: see docs/auth2.md. The password is in STAGING_PASSWORD.",
            "postgres://postgres:postgres@localhost:5432/app2",
            "https://bob:${TOKEN_2026}@git.example/x, http://localhost:3000/@scope/pkg2",
        ] {
            assert_eq!(find(line), None, "{line}");
        }
    }
}
