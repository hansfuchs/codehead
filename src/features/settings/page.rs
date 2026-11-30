//! The page of a setting, in place of the rows: its options (1 to pick), or its entries (add,
//! edit, delete 1 by 1). Each change applies at once.

use ratatui::crossterm::event::{KeyCode, KeyEvent};

use super::form::Form;
use super::kinds::{self, Kind, Opt};
use crate::ui::list_nav::{self, Keys};
use crate::ui::textarea::TextArea;

pub(crate) enum Page {
    Options(Box<Options>),
    Listing(Listing),
}

pub(crate) struct Options {
    pub(crate) choices: Vec<Opt>,
    /// A row past the options: "other", a typed value.
    pub(crate) free: bool,
    pub(crate) cursor: usize,
    /// The typed end of a start (`ssh:`), or the typed value of "other".
    pub(crate) input: Option<TextArea>,
}

pub(crate) struct Listing {
    /// An entry, or the add row past them.
    pub(crate) cursor: usize,
    pub(crate) input: Option<Input>,
    /// `d d`: the 1st `d` armed the delete.
    pub(super) armed: bool,
}

/// The input of 1 entry: its text, or its name and its target.
pub(crate) struct Input {
    /// The entry it edits. None: a new 1.
    pub(crate) at: Option<usize>,
    /// The field with the keys.
    pub(crate) part: usize,
    pub(crate) fields: Vec<TextArea>,
}

impl Page {
    /// The open input.
    pub(crate) fn input(&mut self) -> Option<&mut TextArea> {
        match self {
            Page::Options(options) => options.input.as_mut(),
            Page::Listing(listing) => listing
                .input
                .as_mut()
                .and_then(|input| input.fields.get_mut(input.part)),
        }
    }

    pub(crate) fn typing(&self) -> bool {
        match self {
            Page::Options(options) => options.input.is_some(),
            Page::Listing(listing) => listing.input.is_some(),
        }
    }
}

pub(super) fn text_input(text: &str, hint: &str) -> TextArea {
    let mut input = TextArea::new(true, hint);

    input.set_text(text);
    input.move_end();
    input
}

impl Form {
    /// The entries of the focused list setting: (text, "") or (name, target).
    pub(crate) fn entries(&self) -> Vec<(String, String)> {
        let value = &self.values[self.focus];

        match self.kind() {
            Kind::Pairs { alias, .. } => kinds::split_pairs(value, alias),
            Kind::List(entries) => kinds::split(value, entries)
                .into_iter()
                .map(|entry| (entry, String::new()))
                .collect(),
            _ => Vec::new(),
        }
    }

    /// ENTRIES → the focused setting. False: invalid, 0 change.
    fn store(&mut self, entries: &[(String, String)]) -> bool {
        let value = match self.kind() {
            Kind::Pairs { alias, .. } => kinds::join_pairs(entries, alias),
            Kind::List(list) => {
                let texts: Vec<String> = entries.iter().map(|entry| entry.0.clone()).collect();

                kinds::join(&texts, list)
            }
            _ => return false,
        };

        self.set(self.focus, &value)
    }

    /// The page of the focused setting opens (a setting with options or entries).
    pub(crate) fn open_page(&mut self) {
        let kind = self.kind();

        self.edit = None;

        self.page = match kind {
            Kind::List(_) | Kind::Pairs { .. } => Some(Page::Listing(Listing {
                cursor: 0,
                input: None,
                armed: false,
            })),
            Kind::Choice(_) | Kind::Pick { .. } => Some(Page::Options(Box::new(self.options_page()))),
            _ => None,
        };
    }

    fn options_page(&self) -> Options {
        let options = self.kind().options();
        let value = &self.values[self.focus];
        let default = self.default_of(self.focus);
        let held = if value.is_empty() { &default } else { value };

        let cursor = options
            .iter()
            .position(|option| option.value == *held)
            .or_else(|| {
                options
                    .iter()
                    .position(|option| option.more && held.starts_with(&option.value))
            })
            .unwrap_or(if value.is_empty() { 0 } else { options.len() });

        Options {
            free: self.kind().free(),
            cursor: cursor.min(options.len().saturating_sub(usize::from(!self.kind().free()))),
            choices: options,
            input: None,
        }
    }

    /// The next option of the focused setting (space on its row).
    pub(crate) fn cycle(&mut self) {
        let Kind::Choice(choices) = self.kind() else { return };
        let default = self.default_of(self.focus);
        let value = &self.values[self.focus];
        let held = if value.is_empty() { &default } else { value };
        let at = choices.iter().position(|choice| choice.0 == held).unwrap_or(0);

        self.set(self.focus, choices[(at + 1) % choices.len()].0);
    }

    /// A new alias, its name open (menu → add path alias).
    pub(crate) fn add_alias(&mut self) {
        let Some(at) = self.specs.iter().position(|spec| spec.kind.alias()) else {
            return;
        };

        self.show(at);
        self.open_page();
        self.add_entry();
    }

    fn add_entry(&mut self) {
        let count = self.entries().len();

        self.open_entry(None, count);
    }

    /// The input of entry AT (None: a new 1, on the add row CURSOR).
    fn open_entry(&mut self, at: Option<usize>, cursor: usize) {
        let pairs = self.kind().pairs();
        let (first, second) = at.and_then(|i| self.entries().get(i).cloned()).unwrap_or_default();

        let hint = if self.kind().alias() {
            "~/a/directory/"
        } else {
            "http://host:port/v1"
        };

        let mut fields = vec![text_input(&first, if pairs { "name" } else { "" })];

        if pairs {
            fields.push(text_input(&second, hint));
        }

        self.paths.reset_input();

        if let Some(Page::Listing(listing)) = &mut self.page {
            listing.cursor = cursor;
            listing.input = Some(Input { at, part: 0, fields });
        }
    }

    /// A key of the open page.
    pub(super) fn page_key(&mut self, key: KeyEvent) {
        match self.page.take() {
            Some(Page::Options(options)) => self.options_key(key, *options),
            Some(Page::Listing(listing)) => self.listing_key(key, listing),
            None => {}
        }
    }

    fn options_key(&mut self, key: KeyEvent, mut options: Options) {
        let closed = if options.input.is_some() {
            self.option_input_key(key, &mut options)
        } else {
            self.option_row_key(key, &mut options)
        };

        if !closed {
            self.page = Some(Page::Options(Box::new(options)));
        }
    }

    /// A key of the typed value. True: applied, the page closes.
    fn option_input_key(&mut self, key: KeyEvent, options: &mut Options) -> bool {
        let Some(input) = &mut options.input else { return false };

        match key.code {
            KeyCode::Esc => options.input = None,
            KeyCode::Enter => return self.set(self.focus, input.text().trim().trim_end_matches(':')),
            _ => {
                input.key(key);
            }
        }

        false
    }

    /// A key on the options. True: the page closes.
    fn option_row_key(&mut self, key: KeyEvent, options: &mut Options) -> bool {
        let rows = options.choices.len() + usize::from(options.free);

        match key.code {
            KeyCode::Esc | KeyCode::Left => return true,
            KeyCode::Enter | KeyCode::Char(' ') => return self.pick_option(options),
            _ => options.cursor = moved(&key, options.cursor, rows),
        }

        false
    }

    /// The option under the cursor. True: picked, the page closes.
    pub(super) fn pick_option(&mut self, options: &mut Options) -> bool {
        let value = self.values[self.focus].clone();

        match options.choices.get(options.cursor) {
            Some(option) if option.more => {
                options.input = Some(text_input(typed_start(&value, &option.value), ""));
                false
            }
            Some(option) => self.set(self.focus, &option.value),
            None => {
                options.input = Some(text_input(&value, ""));
                false
            }
        }
    }

    fn listing_key(&mut self, key: KeyEvent, mut listing: Listing) {
        let armed = std::mem::take(&mut listing.armed);
        let count = self.entries().len();

        if listing.input.is_some() {
            self.entry_key(key, &mut listing);
            self.page = Some(Page::Listing(listing));
            return;
        }

        match key.code {
            KeyCode::Esc | KeyCode::Left => return,
            KeyCode::Char('d') if listing.cursor < count && armed => {
                self.delete_entry(&mut listing);
            }
            KeyCode::Char('d') if listing.cursor < count => listing.armed = true,
            KeyCode::Char('a' | ' ') | KeyCode::Enter => {
                let at = (key.code != KeyCode::Char('a') && listing.cursor < count).then_some(listing.cursor);
                let cursor = at.unwrap_or(count);

                self.page = Some(Page::Listing(listing));
                self.open_entry(at, cursor);
                return;
            }
            _ => listing.cursor = moved(&key, listing.cursor, count + 1),
        }

        self.page = Some(Page::Listing(listing));
    }

    fn delete_entry(&mut self, listing: &mut Listing) {
        let mut entries = self.entries();

        if listing.cursor >= entries.len() {
            return;
        }

        entries.remove(listing.cursor);

        if self.store(&entries) {
            listing.cursor = listing.cursor.min(entries.len());
        }
    }

    /// A key of the open entry input.
    fn entry_key(&mut self, key: KeyEvent, listing: &mut Listing) {
        let Some(input) = &mut listing.input else { return };
        let last = input.fields.len() - 1;

        if self.kind().entries().is_some_and(|entries| entries.paths)
            && input.part == last
            && self.paths.key(key, &mut input.fields[last])
        {
            return;
        }

        match key.code {
            KeyCode::Esc => listing.input = None,
            KeyCode::Enter | KeyCode::Down if input.part < last => {
                input.part += 1;
                self.paths.reset_input();
            }
            KeyCode::Up if input.part > 0 => {
                input.part -= 1;
                self.paths.reset_input();
            }
            KeyCode::Enter => self.finish_entry(listing),
            KeyCode::Up | KeyCode::Down => {}
            _ => {
                input.fields[input.part].key(key);
            }
        }
    }

    /// The typed entry → the setting. Invalid: the input stays, the error shows.
    fn finish_entry(&mut self, listing: &mut Listing) {
        let Some(input) = &listing.input else { return };

        let text = |part: usize| {
            input
                .fields
                .get(part)
                .map_or_default(|field| field.text().trim().to_string())
        };

        let entry = (text(0), text(1));
        let mut entries = self.entries();

        if entry.0.is_empty() && entry.1.is_empty() {
            listing.input = None;
            return;
        }

        let at = match input.at {
            Some(at) if at < entries.len() => {
                entries[at] = entry;
                at
            }
            _ => {
                entries.push(entry);
                entries.len() - 1
            }
        };

        if self.store(&entries) {
            listing.input = None;
            listing.cursor = at.min(self.entries().len());
        }
    }
}

/// The text an input of a start opens with: VALUE when it has START, else START.
fn typed_start<'text>(value: &'text str, start: &'text str) -> &'text str {
    if value.starts_with(start) { value } else { start }
}

/// The cursor after KEY on ROWS rows: ↑↓ j k, pgup pgdn, home end.
pub(super) fn moved(key: &KeyEvent, cursor: usize, rows: usize) -> usize {
    let key = match key.code {
        KeyCode::Char('j') => KeyEvent::from(KeyCode::Down),
        KeyCode::Char('k') => KeyEvent::from(KeyCode::Up),
        _ => *key,
    };

    list_nav::key(&key, cursor, rows, 8, Keys::All).unwrap_or(cursor)
}

#[cfg(test)]
#[path = "settings_page_tests.rs"]
mod tests;
