//! A list of saved sessions on screen: what **Resume…** shows, in the window
//! and in the TUI. The same ones as `cliws history` finds.

use std::path::Path;

use serde::Serialize;

use super::{Filter, SavedSession, without_codes};
use crate::adapters::ToolId;
use crate::state;
use crate::term::truncate;

/// How many a list shows. Typing finds the others.
const SHOWN: usize = 200;
/// Screen cells of a title. Without one it's a line of the first prompt, which
/// can be a whole page.
const TITLE_MAX: usize = 200;

/// The first of those that were found.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Page {
    pub items: Vec<Item>,
    /// How many more there are.
    pub more: usize,
}

/// One saved session in a list. [`super::check`] finds it again by its tool,
/// label and id.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Item {
    pub tool: ToolId,
    /// "claude", or with the profiles it belongs to: "claude:work"
    pub label: String,
    pub id: String,
    pub title: String,
    pub dir: String,
    /// "now", "5m", "3h", "2d"
    pub used: String,
}

impl From<&SavedSession> for Item {
    fn from(session: &SavedSession) -> Self {
        let dir = session.dir.as_deref().unwrap_or(Path::new(""));
        Self {
            tool: session.tool,
            label: session.label(),
            id: session.id.clone(),
            title: truncate(&session.title(), TITLE_MAX),
            dir: without_codes(&dir.to_string_lossy()),
            used: state::short_ago(Some(session.used)),
        }
    }
}

/// Those that `query` finds, in `dir` and what is inside it or everywhere, the
/// most recently used first.
pub fn page(all: &[SavedSession], query: &str, dir: Option<&Path>) -> Page {
    let filter = Filter::new(query, dir);
    let found: Vec<&SavedSession> = all.iter().filter(|one| filter.matches(one)).collect();
    let shown = &found[..found.len().min(SHOWN)];
    Page {
        items: shown.iter().copied().map(Item::from).collect(),
        more: found.len() - shown.len(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn session(id: usize, title: &str, dir: &str) -> SavedSession {
        SavedSession {
            tool: ToolId::Claude,
            id: id.to_string(),
            name: Some(title.to_owned()),
            prompt: Some("the sign-in test fails".to_owned()),
            dir: Some(dir.into()),
            used: state::now() - 300,
            changed: 0,
            starts: Vec::new(),
        }
    }

    #[test]
    fn the_list_is_what_cliws_history_finds_in_a_directory_or_everywhere() {
        let all = [
            session(1, "Sửa trang Đà Nẵng", "/code/shop/api"),
            session(2, "Write the guide", "/code/docs"),
        ];
        let ids = |query: &str, dir: Option<&str>| -> Vec<String> {
            let found = page(&all, query, dir.map(Path::new));
            found.items.into_iter().map(|item| item.id).collect()
        };
        assert_eq!(ids("", None), ["1", "2"]);
        assert_eq!(ids("", Some("/code/shop")), ["1"]);
        assert_eq!(ids("da nang", None), ["1"]);
        assert_eq!(ids("SIGN-IN docs", None), ["2"]);
        assert!(ids("guide", Some("/code/shop")).is_empty());

        let first = page(&all, "", None).items.remove(0);
        assert_eq!(first.label, "claude");
        assert_eq!(first.title, "Sửa trang Đà Nẵng");
        assert_eq!(first.used, "5m");
        assert_eq!(Path::new(&first.dir), Path::new("/code/shop/api"));
    }

    #[test]
    fn a_first_prompt_of_a_page_is_cut_to_a_title() {
        let all = [session(1, &"long ".repeat(5_000), "/code")];
        let title = &page(&all, "", None).items[0].title;
        assert_eq!(title.chars().count(), 200);
        assert!(title.ends_with('…'), "{title}");
    }

    #[test]
    fn a_long_list_says_how_many_more_there_are() {
        let all: Vec<_> = (0..SHOWN + 7).map(|n| session(n, "x", "/code")).collect();
        let found = page(&all, "", None);
        assert_eq!((found.items.len(), found.more), (SHOWN, 7));
        assert_eq!(found.items[0].id, "0");
    }

    #[test]
    fn nothing_in_a_list_can_control_the_terminal() {
        let all = [session(1, "a\u{1b}[2Jb", "/code/\u{9b}31m\u{7}docs")];
        let item = page(&all, "", None).items.remove(0);
        assert_eq!(item.title, "a[2Jb");
        assert_eq!(Path::new(&item.dir), Path::new("/code/31mdocs"));
    }
}
