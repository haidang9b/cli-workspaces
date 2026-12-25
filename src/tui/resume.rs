//! Resume…: the list of saved sessions, and the thread behind it.
//!
//! Everything that can take long happens on that thread: reading the CLIs'
//! files, finding what was typed, and looking again at the one that was picked.
//! The list only asks, and shows the answers. It ends when the list is closed.
//!
//! Titles and prompts are on screen and in memory only: never in the config,
//! the state or the log.

use std::io;
use std::path::Path;
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;

use crossterm::event::{KeyCode, KeyEvent};

use crate::adapters::ToolId;
use crate::config::Config;
use crate::history::{self, Filter, Page, Resumable};
use crate::paths::Paths;

use super::app::Target;
use super::form::TextInput;

/// Rows that PgUp and PgDn move by.
const PAGE_ROWS: isize = 10;

/// What the list asks its thread.
#[derive(Debug, PartialEq)]
enum Ask {
    /// Which ones have these words, in the list's directory or everywhere.
    Find {
        number: u64,
        query: String,
        everywhere: bool,
    },
    /// Whether this one can be resumed.
    Check {
        tool: ToolId,
        label: String,
        id: String,
    },
}

/// What the thread says.
#[derive(Debug)]
pub enum Answer {
    /// To the question with this number.
    Found { number: u64, page: Page },
    /// The one that was picked can be resumed.
    Ready(Box<Resumable>),
    /// It can't, or there is no list at all. Says what is missing.
    Refused(String),
}

/// The open list.
pub struct ResumeList {
    /// Which list an answer is for.
    pub id: u64,
    /// Where it was opened: its directory's saved sessions are the ones shown first.
    pub target: Target,
    pub input: TextInput,
    /// Whether it shows those of every directory.
    pub everywhere: bool,
    /// What was found last. `None` while the files are being read.
    pub page: Option<Page>,
    pub selected: usize,
    /// One was picked, and the thread is looking at it.
    pub checking: bool,
    asks: Sender<Ask>,
    /// The numbers of the last question and of the last answer.
    asked: u64,
    answered: u64,
    /// Enter came before the answer: pick the first one when it's there.
    enter: bool,
}

impl ResumeList {
    /// Open the list for `target` and start reading. `tell` gets the answers,
    /// on the list's thread.
    pub fn open(
        id: u64,
        paths: Paths,
        target: Target,
        tell: impl Fn(Answer) + Send + 'static,
    ) -> io::Result<Self> {
        let (asks, questions) = mpsc::channel();
        let dir = target.dir.clone();
        thread::Builder::new()
            .name("saved-sessions".into())
            .spawn(move || answer(&paths, &dir, &questions, tell))?;
        Ok(Self::new(id, target, asks))
    }

    fn new(id: u64, target: Target, asks: Sender<Ask>) -> Self {
        let mut list = Self {
            id,
            target,
            input: TextInput::default(),
            everywhere: false,
            page: None,
            selected: 0,
            checking: false,
            asks,
            asked: 0,
            answered: 0,
            enter: false,
        };
        list.find();
        list
    }

    /// Ask for those that fit what is typed now.
    fn find(&mut self) {
        self.asked += 1;
        self.ask(Ask::Find {
            number: self.asked,
            query: self.input.value().to_owned(),
            everywhere: self.everywhere,
        });
    }

    fn ask(&self, ask: Ask) {
        // It only fails after the thread has said why there is no list.
        let _ = self.asks.send(ask);
    }

    /// Any key but Esc, which closes the list.
    pub fn key(&mut self, key: &KeyEvent) {
        if self.checking {
            return;
        }
        self.enter = false;
        match key.code {
            KeyCode::Enter if self.answered == self.asked => self.pick(self.selected),
            KeyCode::Enter => self.enter = true,
            KeyCode::Up => self.step(-1),
            KeyCode::Down => self.step(1),
            KeyCode::PageUp => self.step(-PAGE_ROWS),
            KeyCode::PageDown => self.step(PAGE_ROWS),
            KeyCode::Tab | KeyCode::BackTab => self.toggle(),
            _ => self.edit(|input| {
                input.handle(key);
            }),
        }
    }

    pub fn paste(&mut self, text: &str) {
        if !self.checking {
            self.edit(|input| input.insert_str(text));
        }
    }

    fn edit(&mut self, change: impl FnOnce(&mut TextInput)) {
        let before = self.input.value().to_owned();
        change(&mut self.input);
        if self.input.value() != before {
            self.find();
        }
    }

    /// Show those of every directory, or only of the one it was opened for.
    pub fn toggle(&mut self) {
        if !self.checking {
            self.everywhere = !self.everywhere;
            self.find();
        }
    }

    /// Move the selection by `delta`, up to the ends.
    pub fn step(&mut self, delta: isize) {
        if !self.checking {
            let count = self.page.as_ref().map_or(0, |page| page.items.len());
            let last = count.saturating_sub(1);
            self.selected = self.selected.saturating_add_signed(delta).min(last);
        }
    }

    /// The user wants the one in row `index`: look at it as it is now, since the
    /// list may have been open for a while.
    pub fn pick(&mut self, index: usize) {
        let item = self.page.as_ref().and_then(|page| page.items.get(index));
        let Some(item) = item.filter(|_| !self.checking) else {
            return;
        };
        self.ask(Ask::Check {
            tool: item.tool,
            label: item.label.clone(),
            id: item.id.clone(),
        });
        self.selected = index;
        self.checking = true;
    }

    /// Show what was found, unless something else was typed meanwhile.
    pub fn found(&mut self, number: u64, page: Page) {
        if number != self.asked {
            return;
        }
        self.answered = number;
        self.page = Some(page);
        self.selected = 0;
        if std::mem::take(&mut self.enter) {
            self.pick(0);
        }
    }
}

/// The list's thread: read everything once, then answer until the list is closed.
fn answer(paths: &Paths, dir: &Path, questions: &Receiver<Ask>, tell: impl Fn(Answer)) {
    // Without the config those of profiles would be missing: say why instead.
    let all = match Config::load(&paths.config_file()) {
        Ok(config) => history::list_with(paths, &config, None),
        Err(err) => return tell(Answer::Refused(format!("{err:#}"))),
    };
    while let Ok(mut ask) = questions.recv() {
        // Typing can be faster than finding, and only the last question counts.
        while let Ok(newer) = questions.try_recv() {
            ask = newer;
        }
        tell(match ask {
            Ask::Find {
                number,
                query,
                everywhere,
            } => Answer::Found {
                number,
                page: history::page(&all, &Filter::new(&query, (!everywhere).then_some(dir))),
            },
            Ask::Check { tool, label, id } => match history::check(paths, tool, &label, &id) {
                Ok(found) => Answer::Ready(Box::new(found)),
                Err(err) => Answer::Refused(format!("{err:#}")),
            },
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::history::Item;
    use crossterm::event::KeyModifiers;

    /// A list whose thread is the test.
    fn list() -> (ResumeList, Receiver<Ask>) {
        let (asks, questions) = mpsc::channel();
        let target = Target {
            workspace: Some("shop".into()),
            dir: "/code/shop".into(),
            name: "shop".into(),
            icon: None,
            rgb: None,
        };
        (ResumeList::new(1, target, asks), questions)
    }

    fn page(ids: &[&str]) -> Page {
        let item = |id: &&str| Item {
            tool: ToolId::Claude,
            label: "claude:work".into(),
            id: (*id).to_owned(),
            title: format!("About {id}"),
            dir: "/code/shop".into(),
            used: "5m".into(),
        };
        Page {
            items: ids.iter().map(item).collect(),
            more: 0,
        }
    }

    fn press(list: &mut ResumeList, code: KeyCode) {
        list.key(&KeyEvent::new(code, KeyModifiers::NONE));
    }

    fn write(list: &mut ResumeList, text: &str) {
        for c in text.chars() {
            press(list, KeyCode::Char(c));
        }
    }

    fn find(number: u64, query: &str, everywhere: bool) -> Ask {
        Ask::Find {
            number,
            query: query.to_owned(),
            everywhere,
        }
    }

    fn check(id: &str) -> Ask {
        Ask::Check {
            tool: ToolId::Claude,
            label: "claude:work".into(),
            id: id.to_owned(),
        }
    }

    fn asked(questions: &Receiver<Ask>) -> Vec<Ask> {
        questions.try_iter().collect()
    }

    #[test]
    fn it_starts_with_the_directorys_own_and_tab_switches_to_all_and_back() {
        let (mut list, questions) = list();
        assert!(list.page.is_none(), "still reading");
        press(&mut list, KeyCode::Tab);
        press(&mut list, KeyCode::Tab);
        assert_eq!(
            asked(&questions),
            [find(1, "", false), find(2, "", true), find(3, "", false)]
        );
    }

    #[test]
    fn typing_finds_anew_and_an_answer_to_an_older_question_is_ignored() {
        let (mut list, questions) = list();
        list.found(1, page(&["a", "b"]));
        press(&mut list, KeyCode::Down);
        write(&mut list, "lo");
        press(&mut list, KeyCode::Left); // moves in the text, and finds nothing new
        assert_eq!(
            asked(&questions),
            [
                find(1, "", false),
                find(2, "l", false),
                find(3, "lo", false)
            ]
        );
        list.found(2, page(&["l"]));
        assert_eq!(list.page, Some(page(&["a", "b"])));
        list.found(3, page(&["lo", "log"]));
        assert_eq!(list.page, Some(page(&["lo", "log"])));
        assert_eq!(list.selected, 0, "the first of the new ones");
    }

    #[test]
    fn an_enter_that_came_too_early_picks_from_what_was_typed() {
        let (mut list, questions) = list();
        list.found(1, page(&["a", "b"]));
        write(&mut list, "b");
        press(&mut list, KeyCode::Enter);
        assert!(!list.checking, "not the one that is still on top");
        asked(&questions);
        list.found(2, page(&["b"]));
        assert!(list.checking);
        assert_eq!(asked(&questions), [check("b")]);

        // Going on typing takes it back.
        let (mut list, questions) = self::list();
        press(&mut list, KeyCode::Enter);
        write(&mut list, "b");
        asked(&questions);
        list.found(2, page(&["b"]));
        assert!(!list.checking);
        assert_eq!(asked(&questions), []);
    }

    #[test]
    fn enter_picks_the_selected_one_and_then_only_the_answer_counts() {
        let (mut list, questions) = list();
        list.found(1, page(&["a", "b", "c"]));
        asked(&questions);
        press(&mut list, KeyCode::PageDown);
        assert_eq!(list.selected, 2, "up to the last");
        press(&mut list, KeyCode::Down);
        press(&mut list, KeyCode::Up);
        press(&mut list, KeyCode::Enter);
        assert_eq!(asked(&questions), [check("b")]);
        assert!(list.checking);

        press(&mut list, KeyCode::Enter);
        press(&mut list, KeyCode::Tab);
        write(&mut list, "x");
        list.paste("y");
        list.pick(0);
        assert_eq!(asked(&questions), []);
        assert_eq!(list.input.value(), "");
        assert!(!list.everywhere);
    }

    #[test]
    fn there_is_nothing_to_pick_in_an_empty_list() {
        let (mut list, questions) = list();
        list.found(1, page(&[]));
        asked(&questions);
        press(&mut list, KeyCode::Down);
        press(&mut list, KeyCode::Enter);
        list.pick(3);
        assert!(!list.checking);
        assert_eq!(asked(&questions), []);
    }

    #[test]
    fn a_paste_is_typed_in_one_go() {
        let (mut list, questions) = list();
        asked(&questions);
        list.paste("login\r\n");
        assert_eq!(asked(&questions), [find(2, "login", false)]);
    }
}
