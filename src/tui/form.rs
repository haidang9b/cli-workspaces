//! Small popup widgets: a one-line text field, a pick list, and the
//! new-workspace form.

use std::path::{Path, PathBuf};

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use unicode_width::UnicodeWidthStr;

use crate::color::{self, Rgb};
use crate::icon;

/// One line of editable text.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TextInput {
    text: String,
    /// Cursor position, in chars.
    cursor: usize,
}

impl TextInput {
    pub fn new(text: &str) -> Self {
        Self {
            text: text.to_owned(),
            cursor: text.chars().count(),
        }
    }

    pub fn value(&self) -> &str {
        &self.text
    }

    pub fn set(&mut self, text: &str) {
        *self = Self::new(text);
    }

    /// Insert text at the cursor. Line breaks and other control characters are dropped.
    pub fn insert_str(&mut self, text: &str) {
        for c in text.chars().filter(|c| !c.is_control()) {
            let at = self.byte_at(self.cursor);
            self.text.insert(at, c);
            self.cursor += 1;
        }
    }

    /// Screen cells before the cursor, for placing the terminal cursor.
    pub fn cursor_width(&self) -> usize {
        self.text[..self.byte_at(self.cursor)].width()
    }

    fn byte_at(&self, chars: usize) -> usize {
        self.text
            .char_indices()
            .nth(chars)
            .map_or(self.text.len(), |(i, _)| i)
    }

    /// Apply an editing key. Returns whether the key was used.
    pub fn handle(&mut self, key: &KeyEvent) -> bool {
        let len = self.text.chars().count();
        match key.code {
            KeyCode::Char('u') if key.modifiers.contains(KeyModifiers::CONTROL) => {
                self.set("");
            }
            KeyCode::Char(c) if !key.modifiers.contains(KeyModifiers::CONTROL) => {
                self.insert_str(&c.to_string());
            }
            KeyCode::Backspace if self.cursor > 0 => {
                self.cursor -= 1;
                let at = self.byte_at(self.cursor);
                self.text.remove(at);
            }
            KeyCode::Delete if self.cursor < len => {
                let at = self.byte_at(self.cursor);
                self.text.remove(at);
            }
            KeyCode::Left => self.cursor = self.cursor.saturating_sub(1),
            KeyCode::Right => self.cursor = (self.cursor + 1).min(len),
            KeyCode::Home => self.cursor = 0,
            KeyCode::End => self.cursor = len,
            KeyCode::Backspace | KeyCode::Delete => {}
            _ => return false,
        }
        true
    }
}

/// A list of choices. Disabled items are shown but can't be picked.
#[derive(Debug, Clone)]
pub struct Menu<T> {
    pub items: Vec<MenuItem<T>>,
    pub selected: usize,
}

#[derive(Debug, Clone)]
pub struct MenuItem<T> {
    pub value: T,
    /// Icon and its color, drawn before the text.
    pub icon: Option<(String, Option<Rgb>)>,
    pub text: String,
    /// Dim text after the label, such as a folder or "not installed".
    pub detail: String,
    pub enabled: bool,
}

impl<T> MenuItem<T> {
    pub fn new(value: T, text: impl Into<String>) -> Self {
        Self {
            value,
            icon: None,
            text: text.into(),
            detail: String::new(),
            enabled: true,
        }
    }

    pub fn detail(mut self, detail: impl Into<String>) -> Self {
        self.detail = detail.into();
        self
    }

    pub fn icon(mut self, icon: Option<(String, Option<Rgb>)>) -> Self {
        self.icon = icon;
        self
    }

    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }
}

pub enum MenuAction<'a, T> {
    None,
    Cancel,
    Pick(&'a T),
}

impl<T> Menu<T> {
    pub fn new(items: Vec<MenuItem<T>>) -> Self {
        let selected = items.iter().position(|item| item.enabled).unwrap_or(0);
        Self { items, selected }
    }

    /// Move the selection by `delta`, skipping disabled items.
    pub fn step(&mut self, delta: isize) {
        let len = self.items.len() as isize;
        if len == 0 {
            return;
        }
        let mut index = self.selected as isize;
        for _ in 0..len {
            index = (index + delta).rem_euclid(len);
            if self.items[index as usize].enabled {
                self.selected = index as usize;
                return;
            }
        }
    }

    pub fn select(&mut self, index: usize) -> bool {
        match self.items.get(index) {
            Some(item) if item.enabled => {
                self.selected = index;
                true
            }
            _ => false,
        }
    }

    pub fn handle(&mut self, key: &KeyEvent) -> MenuAction<'_, T> {
        match key.code {
            KeyCode::Esc | KeyCode::Char('q') => MenuAction::Cancel,
            KeyCode::Up | KeyCode::Char('k') | KeyCode::BackTab => {
                self.step(-1);
                MenuAction::None
            }
            KeyCode::Down | KeyCode::Char('j') | KeyCode::Tab => {
                self.step(1);
                MenuAction::None
            }
            KeyCode::Char(c @ '1'..='9') => {
                let index = c as usize - '1' as usize;
                if self.select(index) {
                    MenuAction::Pick(&self.items[index].value)
                } else {
                    MenuAction::None
                }
            }
            KeyCode::Enter => self.picked(),
            _ => MenuAction::None,
        }
    }

    pub fn picked(&self) -> MenuAction<'_, T> {
        match self.items.get(self.selected) {
            Some(item) if item.enabled => MenuAction::Pick(&item.value),
            _ => MenuAction::None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Field {
    Name,
    Folder,
    Icon,
    Color,
}

impl Field {
    pub const ALL: [Field; 4] = [Field::Name, Field::Folder, Field::Icon, Field::Color];

    pub fn label(self) -> &'static str {
        match self {
            Field::Name => "Name",
            Field::Folder => "Folder",
            Field::Icon => "Icon",
            Field::Color => "Color",
        }
    }
}

pub enum FormAction {
    None,
    Cancel,
    Submit,
}

/// The "+ New workspace" form. Saving goes through `workspaces::create`,
/// the same code as `termdock ws add`.
#[derive(Debug, Clone)]
pub struct WorkspaceForm {
    pub name: TextInput,
    pub folder: TextInput,
    pub icon: TextInput,
    pub color: TextInput,
    pub field: Field,
    pub error: Option<String>,
}

impl WorkspaceForm {
    pub fn new(folder: &Path) -> Self {
        Self {
            name: TextInput::default(),
            folder: TextInput::new(&folder.display().to_string()),
            icon: TextInput::default(),
            color: TextInput::default(),
            field: Field::Name,
            error: None,
        }
    }

    pub fn input(&self, field: Field) -> &TextInput {
        match field {
            Field::Name => &self.name,
            Field::Folder => &self.folder,
            Field::Icon => &self.icon,
            Field::Color => &self.color,
        }
    }

    fn input_mut(&mut self) -> &mut TextInput {
        match self.field {
            Field::Name => &mut self.name,
            Field::Folder => &mut self.folder,
            Field::Icon => &mut self.icon,
            Field::Color => &mut self.color,
        }
    }

    fn move_field(&mut self, delta: isize) {
        let index = Field::ALL
            .iter()
            .position(|f| *f == self.field)
            .unwrap_or(0) as isize;
        let next = (index + delta).rem_euclid(Field::ALL.len() as isize) as usize;
        self.field = Field::ALL[next];
    }

    pub fn paste(&mut self, text: &str) {
        self.input_mut().insert_str(text.trim());
        self.error = None;
    }

    pub fn handle(&mut self, key: &KeyEvent) -> FormAction {
        match key.code {
            KeyCode::Esc => return FormAction::Cancel,
            KeyCode::Enter => return FormAction::Submit,
            KeyCode::Tab | KeyCode::Down => self.move_field(1),
            KeyCode::BackTab | KeyCode::Up => self.move_field(-1),
            // Left/Right browse the built-in icons and colors.
            KeyCode::Left | KeyCode::Right if matches!(self.field, Field::Icon | Field::Color) => {
                let delta = if key.code == KeyCode::Left { -1 } else { 1 };
                let choices: Vec<&str> = match self.field {
                    Field::Icon => icon::BUILT_IN.iter().map(|(name, _)| *name).collect(),
                    _ => color::NAMED.iter().map(|(name, _)| *name).collect(),
                };
                let input = self.input_mut();
                let next = cycle(&choices, input.value(), delta);
                input.set(next);
            }
            _ => {
                if self.input_mut().handle(key) {
                    self.error = None;
                }
            }
        }
        FormAction::None
    }

    /// Name, folder, icon and color as typed; empty optional fields are `None`.
    pub fn values(&self) -> (String, Option<PathBuf>, Option<String>, Option<String>) {
        let optional = |input: &TextInput| {
            let text = input.value().trim();
            (!text.is_empty()).then(|| text.to_owned())
        };
        (
            self.name.value().trim().to_owned(),
            optional(&self.folder).map(PathBuf::from),
            optional(&self.icon),
            optional(&self.color),
        )
    }

    /// The icon symbol and color as they'd look, for the preview line.
    pub fn preview(&self) -> (Option<String>, Option<Rgb>) {
        let (_, _, icon, color) = self.values();
        (
            icon.map(|text| icon::resolve(&text).to_owned()),
            color.and_then(|text| color::parse(&text).ok()),
        )
    }
}

/// The choice after (or before) `current`, wrapping around; "" (none) sits between the ends.
fn cycle<'a>(choices: &[&'a str], current: &str, delta: isize) -> &'a str {
    let mut all = vec![""];
    all.extend_from_slice(choices);
    let index = all
        .iter()
        .position(|c| c.eq_ignore_ascii_case(current.trim()))
        .unwrap_or(0) as isize;
    all[(index + delta).rem_euclid(all.len() as isize) as usize]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crossterm::event::KeyEventKind;

    fn press(code: KeyCode) -> KeyEvent {
        KeyEvent::new_with_kind(code, KeyModifiers::NONE, KeyEventKind::Press)
    }

    #[test]
    fn text_input_edits_at_the_cursor() {
        let mut input = TextInput::new("ac");
        input.handle(&press(KeyCode::Left));
        input.handle(&press(KeyCode::Char('b')));
        assert_eq!(input.value(), "abc");
        input.handle(&press(KeyCode::Home));
        input.handle(&press(KeyCode::Delete));
        assert_eq!(input.value(), "bc");
        input.handle(&press(KeyCode::End));
        input.handle(&press(KeyCode::Backspace));
        assert_eq!(input.value(), "b");
        input.insert_str("🚀\r\nx");
        assert_eq!(input.value(), "b🚀x");
        assert_eq!(input.cursor_width(), 4);
    }

    #[test]
    fn menu_skips_disabled_items() {
        let mut menu = Menu::new(vec![
            MenuItem::new(0, "a"),
            MenuItem::new(1, "b").enabled(false),
            MenuItem::new(2, "c"),
        ]);
        menu.step(1);
        assert_eq!(menu.selected, 2);
        menu.step(1);
        assert_eq!(menu.selected, 0);
        assert!(!menu.select(1));
        assert!(matches!(
            menu.handle(&press(KeyCode::Char('3'))),
            MenuAction::Pick(2)
        ));
        assert!(matches!(
            menu.handle(&press(KeyCode::Esc)),
            MenuAction::Cancel
        ));
    }

    #[test]
    fn form_cycles_icons_and_colors_and_reports_values() {
        let mut form = WorkspaceForm::new(Path::new("/work/api"));
        for c in "api".chars() {
            form.handle(&press(KeyCode::Char(c)));
        }
        form.handle(&press(KeyCode::Tab));
        form.handle(&press(KeyCode::Tab));
        assert_eq!(form.field, Field::Icon);
        form.handle(&press(KeyCode::Right));
        assert_eq!(form.icon.value(), icon::BUILT_IN[0].0);
        form.handle(&press(KeyCode::Left));
        assert_eq!(form.icon.value(), "");
        form.handle(&press(KeyCode::Left));
        assert_eq!(form.icon.value(), icon::BUILT_IN.last().unwrap().0);

        form.handle(&press(KeyCode::Down));
        form.handle(&press(KeyCode::Right));
        assert_eq!(form.color.value(), "red");

        let (name, dir, icon_value, color_value) = form.values();
        assert_eq!(name, "api");
        assert_eq!(dir, Some(PathBuf::from("/work/api")));
        assert!(icon_value.is_some());
        assert_eq!(color_value.as_deref(), Some("red"));
        assert!(form.preview().1.is_some());
        assert!(matches!(
            form.handle(&press(KeyCode::Enter)),
            FormAction::Submit
        ));
    }
}
