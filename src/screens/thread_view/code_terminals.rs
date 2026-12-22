//! The code tab's panes beside the editor: the chat, the terminals, the small menu.

use super::code_tab::CodeTab;
use super::{Frame, KeyEvent, MouseButton, MouseEvent, MouseEventKind, Pane, Position, Rect, Region, View};
use crate::features::code;
use crate::features::terminals::Place;
use crate::screens::code_panes::{CodePanes, Keys, Step, editor_has_keys};
use crate::screens::quick_menu::{Action, Menu};
use std::path::Path;

/// The rows the chat needs under or beside the other panes.
const CHAT_ROWS: u16 = 10;

impl CodeTab {
    fn place(&self) -> Place<'_> {
        Place {
            dir: &self.dir,
            pending: self.waiting,
            chat: "chat",
        }
    }

    pub(super) fn with_panes<R>(&mut self, act: impl FnOnce(&mut CodePanes, &Place) -> R) -> R {
        let place = Place {
            dir: &self.dir,
            pending: self.waiting,
            chat: "chat",
        };

        act(&mut self.side, &place)
    }

    /// The terminals' list or question is open.
    pub(super) fn floats(&self) -> bool {
        self.side.terminals.floats()
    }

    pub(super) fn terminal_keys(&self) -> bool {
        self.side.terminals.has_keys(&self.place())
    }
}

impl View {
    /// The part of the code tab with the keys.
    pub(super) fn code_keys(&self) -> Keys {
        match self.region() {
            Region::View => Keys::Editor,
            Region::Terminal => Keys::Terminal,
            _ => Keys::Chat,
        }
    }

    /// The keys are about to go from the code tab's part WAS to REGION.
    pub(super) fn code_region(&mut self, was: Keys, region: Region) {
        match region {
            Region::Terminal => {}
            Region::View => self.panes.code.side.terminals.leave(),
            _ => self.panes.code.side.focus_chat(was),
        }
    }

    /// The panes' places in AREA (the last row: the footer's): (the chat with that row, or the editor; the editor).
    pub(super) fn code_bounds(&mut self, area: Rect) -> (Rect, Option<Rect>) {
        let keys = self.code_keys();
        let body = Rect {
            height: area.height.saturating_sub(1),
            ..area
        };

        self.panes
            .code
            .with_panes(|panes, place| panes.place(body, keys, CHAT_ROWS, place));

        let layout = self.panes.code.side.layout;

        self.layout.wide_split = !layout.chat.is_empty();

        if layout.chat.is_empty() {
            return (area, None);
        }

        let chat = Rect {
            height: layout.chat.height + 1,
            ..layout.chat
        };

        (chat, Some(layout.editor))
    }

    pub(super) fn draw_terminals(&mut self, frame: &mut Frame) {
        let cursor = self
            .panes
            .code
            .with_panes(|panes, place| panes.terminals.draw(frame, place));

        if let Some((at, shape)) = cursor.filter(|_| !self.code_covered()) {
            frame.set_cursor_position(at);
            self.panes.code.shape = Some(shape);
        }
    }

    /// The question and the small menu over the code tab.
    pub(super) fn draw_code_floats(&mut self, frame: &mut Frame) {
        if self.panes.pane != Pane::Code {
            return;
        }

        let keys = self.code_keys();

        self.panes
            .code
            .with_panes(|panes, place| panes.draw_over(frame.buffer_mut(), keys, place));
    }

    /// Something is open over the code tab: the terminal's cursor stays hidden.
    pub(super) fn code_covered(&self) -> bool {
        self.overlay_open() || self.panes.code.side.menu_open()
    }

    /// The code tab's keys: the small menu, the terminals, then the editor.
    pub(super) fn key_code(&mut self, key: KeyEvent) -> Option<bool> {
        if self.panes.pane != Pane::Code || self.overlay_open() {
            return None;
        }

        let tabs = Pane::ALL.len();
        let menu = self.panes.code.side.menu_open();

        if self.editor_keys() && !menu && code::tab_key(&key, tabs) == Some(1) {
            self.toast(editor_has_keys("chat"));
            return Some(false);
        }

        let keys = self.code_keys();
        let step = self
            .panes
            .code
            .with_panes(|panes, place| panes.key(&key, keys, tabs, place));

        if step != Step::Pass {
            self.keys.last_esc = None;
        }

        self.code_step(step).or_else(|| self.key_editor(key))
    }

    /// True: taken.
    pub(super) fn mouse_code(&mut self, event: MouseEvent) -> bool {
        if self.panes.pane != Pane::Code || self.overlay_open() {
            return false;
        }

        let keys = self.code_keys();
        let step = self
            .panes
            .code
            .with_panes(|panes, place| panes.mouse(event, keys, place));
        if step == Step::Pass {
            return false;
        }

        if matches!(event.kind, MouseEventKind::Down(MouseButton::Left)) {
            self.close_prompt_dropdowns();
        }

        self.code_step(step);

        true
    }

    /// A click at AT on the top bar's chips. True: taken.
    pub(super) fn click_code_chip(&mut self, at: Position) -> bool {
        use crate::features::terminals::Chip;

        let Some(chip) = self.panes.code.side.chips.at(at) else {
            return false;
        };

        let step = if self.panes.pane == Pane::Code {
            let keys = self.code_keys();

            self.panes
                .code
                .with_panes(|panes, place| panes.click_chip(at, keys, place))
        } else {
            self.go_to(Pane::Code);
            self.panes.code.with_panes(|panes, place| match chip {
                Chip::Failed => panes.show_missed(place),
                Chip::Chat | Chip::Terminals => panes.show_terminals(place),
            })
        };

        self.code_step(step);

        true
    }

    /// What STEP asks of the view; None: the key is not the panes'. True: the view ends.
    fn code_step(&mut self, step: Step) -> Option<bool> {
        self.stream.dirty |= step != Step::Pass;

        match step {
            Step::Pass => return None,
            Step::Taken => {}
            Step::Keys(Keys::Editor) => self.set_region(Region::View),
            Step::Keys(Keys::Chat) => self.set_region(Region::Prompt),
            Step::Keys(Keys::Terminal) if self.region() == Region::Terminal => {}
            Step::Keys(Keys::Terminal) => self.set_region(Region::Terminal),
            Step::Draft(text) => {
                self.set_region(Region::Prompt);
                self.panes.code.side.back_to_terminal();
                self.paste(&text);
            }
            Step::Open(path) => self.open_output(&path),
            Step::Say(text) => self.toast(text),
            Step::Commands => {
                let items = self.menu_items();

                self.menu = Some(Menu::child(items, "code tab · all commands"));
            }
            Step::Letter(letter) => return Some(self.code_letter(letter)),
        }

        Some(false)
    }

    fn open_output(&mut self, path: &Path) {
        if !self.open_in_code_tab(Some((path, 1))) {
            self.toast(code::no_editor());
        }
    }

    /// LETTER runs its row of the whole menu; no such row: the small menu stays.
    fn code_letter(&mut self, letter: char) -> bool {
        let action = Menu::new(self.menu_items()).letter(letter);
        if action == Action::None {
            return false;
        }

        self.panes.code.side.close_menu();
        self.menu_action(action)
    }

    /// The code tab leaves the screen: its small menu closes, its terminals wake no frame.
    pub(super) fn leave_code(&mut self) {
        code::with(&self.panes.code.dir, |session| session.focus(false));

        self.panes.code.with_panes(|panes, place| {
            panes.close_menu();
            panes.terminals.away(place);
        });
    }
}
