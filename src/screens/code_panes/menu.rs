//! The code tab's menu (alt+m): the panes, the terminals, all commands. Each row says what it does now.

use super::menu_draw::Row;
use super::{CodePanes, Keys, Step, beside};
use crate::domain::terminals;
use crate::features::code::{host_key, tab_key};
use crate::features::terminals::{Act, Place};
use crate::infra::config;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
use ratatui::layout::{Position, Rect};

/// A row the cursor stops on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Item {
    #[default]
    Chat,
    Terminals,
    Terminal(usize),
    Draft,
    Output,
    All,
}

/// Where a click does what.
#[derive(Clone, Copy)]
pub(super) enum Hit {
    Row(Item),
    Do(Act),
}

#[derive(Default)]
pub(super) struct CodeMenu {
    pub at: Item,
    pub area: Rect,
    pub hits: Vec<(Rect, Hit)>,
}

fn verb(shown: bool, keys: bool) -> &'static str {
    match (shown, keys) {
        (false, _) => "show",
        (true, false) => "go to",
        (true, true) => "hide",
    }
}

fn numbers(place: &Place) -> Vec<usize> {
    if place.pending {
        return Vec::new();
    }

    terminals::with(place.dir, |all| {
        all.all.iter().map(|terminal| terminal.number).collect()
    })
}

fn items(place: &Place) -> Vec<Item> {
    let numbers = numbers(place);
    let mut items = vec![Item::Chat, Item::Terminals];

    if !numbers.is_empty() {
        items.extend(numbers.into_iter().map(Item::Terminal));
        items.extend([Item::Draft, Item::Output]);
    }

    items.push(Item::All);

    items
}

impl CodePanes {
    pub(crate) fn menu_open(&self) -> bool {
        self.menu.is_some()
    }

    /// The menu with its cursor on the terminal that is shown; what floats over the terminals closes.
    pub(crate) fn open_menu(&mut self, place: &Place) {
        self.terminals.cancel();
        self.menu = Some(CodeMenu::default());

        let current = numbers(place)
            .into_iter()
            .find(|number| *number == terminals::with(place.dir, |all| all.current))
            .filter(|_| self.terminals.open(place));

        if let Some(number) = current {
            self.point(Item::Terminal(number));
        }
    }

    /// Back from the whole quick menu.
    pub(crate) fn reopen_menu(&mut self) {
        self.menu = Some(CodeMenu::default());
        self.point(Item::All);
    }

    pub(crate) fn close_menu(&mut self) {
        self.menu = None;
        self.terminals.cancel();
    }

    /// The cursor on ITEM; on a terminal the pane shows that one, and the 2 rows under it mean it.
    fn point(&mut self, item: Item) {
        match item {
            Item::Terminal(number) => self.terminals.mark(number),
            Item::Draft | Item::Output => {}
            _ => self.terminals.cancel(),
        }

        if let Some(menu) = &mut self.menu {
            menu.at = item;
        }
    }

    /// The terminal the cursor meant ended: the cursor goes to the terminals' row, never to another terminal.
    pub(super) fn settle_menu(&mut self, place: &Place) {
        let Some(at) = self.menu.as_ref().map(|menu| menu.at) else {
            return;
        };

        if self.terminals.lost_mark(place) || !items(place).contains(&at) {
            self.point(Item::Terminals);
        }
    }

    fn move_cursor(&mut self, down: bool, place: &Place) {
        let items = items(place);
        let step = if down { 1 } else { items.len() - 1 };
        let at = self.menu.as_ref().map_or(Item::Chat, |menu| menu.at);
        let row = items.iter().position(|item| *item == at).unwrap_or(0);

        self.point(items[(row + step) % items.len()]);
    }

    pub(super) fn rows(&self, keys: Keys, room: usize, place: &Place) -> Vec<(Item, Row)> {
        let open = self.terminals.open(place);
        let chat = format!("{} the {}", verb(self.chat, keys == Keys::Chat), beside(place));
        let shown = format!("{} the terminals", verb(open, keys == Keys::Terminal));
        let quick = format!("{} ▸", config::quick_key().label);
        let to_chat = if place.chat == "chat" { "chat" } else { "form" };
        let listed = self.terminals.list(place, room);
        let some = !listed.is_empty();

        let mut rows = vec![
            (Item::Chat, Row::new("c", chat)),
            (Item::Terminals, Row::new("t", shown).state(place)),
        ];

        rows.extend(
            listed
                .into_iter()
                .map(|terminal| (Item::Terminal(terminal.number), Row::terminal(terminal))),
        );

        if some {
            rows.push((Item::Draft, Row::new("", format!("text to the {to_chat}"))));
            rows.push((Item::Output, Row::new("", "output in the editor".into())));
        }

        rows.push((Item::All, Row::new("m", "all commands".into()).end(quick)));

        rows
    }

    fn run(&mut self, item: Item, keys: Keys, place: &Place) -> Step {
        match item {
            Item::Draft => return self.act(Act::Draft, place),
            Item::Output => return self.act(Act::Output, place),
            _ => self.close_menu(),
        }

        match item {
            Item::Chat => self.toggle_chat(keys, place),
            Item::Terminals => self.toggle_terminals(keys, place),
            Item::Terminal(number) => {
                let outcome = self.terminals.go(place, number);

                self.step(outcome, place)
            }
            _ => Step::Commands,
        }
    }

    /// ACT on the marked terminal, else the current one; the menu stays when it can't be done.
    fn act(&mut self, act: Act, place: &Place) -> Step {
        // the owner sees which one ends before it does
        let on_terminal = matches!(&self.menu, Some(menu) if matches!(menu.at, Item::Terminal(_)));

        if act == Act::End && !on_terminal {
            let current = terminals::with(place.dir, |all| all.current);

            self.point(Item::Terminal(self.terminals.marked().unwrap_or(current)));
            return Step::Taken;
        }

        let outcome = self.terminals.act(act, place);
        let step = self.step(outcome, place);

        if !matches!(step, Step::Say(_)) {
            self.menu = None;
        }

        step
    }

    pub(super) fn menu_key(&mut self, key: &KeyEvent, keys: Keys, tabs: usize, place: &Place) -> Step {
        let Some(at) = self.menu.as_ref().map(|menu| menu.at) else {
            return Step::Pass;
        };

        if config::quick_key().matches(key) {
            return self.run(Item::All, keys, place);
        }

        if config::is_terminal_key(key) {
            self.close_menu();
            let outcome = self.terminals.key(key, place);

            return self.step(outcome, place);
        }

        // alt may still be down after the key that opened the menu
        let letter = match key.code {
            KeyCode::Char(letter) if !key.modifiers.contains(KeyModifiers::CONTROL) => {
                Some(letter.to_ascii_lowercase())
            }
            _ => None,
        };
        if let Some(number) = letter
            .and_then(|letter| letter.to_digit(10))
            .map(|digit| digit as usize)
            && numbers(place).contains(&number)
        {
            return self.run(Item::Terminal(number), keys, place);
        }

        if tab_key(key, tabs).is_some() || (host_key(key, tabs) && letter.is_none()) {
            self.close_menu();
            return Step::Pass;
        }

        if let Some(letter) = letter {
            return self.menu_letter(letter, keys, place);
        }

        match key.code {
            KeyCode::Up => self.move_cursor(false, place),
            KeyCode::Down => self.move_cursor(true, place),
            KeyCode::Esc | KeyCode::Tab | KeyCode::BackTab => self.close_menu(),
            KeyCode::Right if at == Item::All => return self.run(at, keys, place),
            KeyCode::Enter => return self.run(at, keys, place),
            _ => {}
        }

        Step::Taken
    }

    fn menu_letter(&mut self, letter: char, keys: Keys, place: &Place) -> Step {
        let act = match letter {
            'c' => return self.run(Item::Chat, keys, place),
            't' => return self.run(Item::Terminals, keys, place),
            'm' => return self.run(Item::All, keys, place),
            '+' | '=' => Act::New,
            '/' => Act::Tile,
            'x' => Act::End,
            'p' => Act::Move,
            letter if letter.is_alphabetic() => return Step::Letter(letter),
            _ => return Step::Taken,
        };

        // the row of actions is there with the 1st terminal
        if numbers(place).is_empty() {
            return Step::Taken;
        }

        self.act(act, place)
    }

    pub(super) fn menu_mouse(&mut self, event: MouseEvent, keys: Keys, place: &Place) -> Step {
        let at = Position::new(event.column, event.row);

        let Some(menu) = &self.menu else {
            return Step::Pass;
        };

        let hit = menu
            .hits
            .iter()
            .find(|(area, _)| area.contains(at))
            .map(|(_, hit)| *hit);
        let inside = menu.area.contains(at);

        match event.kind {
            MouseEventKind::Down(MouseButton::Left) => {}
            MouseEventKind::ScrollUp | MouseEventKind::ScrollDown => {
                self.move_cursor(event.kind == MouseEventKind::ScrollDown, place);
                return Step::Taken;
            }
            _ => return Step::Taken,
        }

        match hit {
            Some(Hit::Row(item)) => return self.run(item, keys, place),
            Some(Hit::Do(act)) => return self.act(act, place),
            None if !inside => self.close_menu(),
            None => {}
        }

        Step::Taken
    }
}

#[cfg(test)]
#[path = "code_panes_menu_tests.rs"]
mod tests;
