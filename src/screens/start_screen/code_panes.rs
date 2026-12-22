//! What is beside the editor of the start screen's code tab: the new-thread form, the terminals, the small menu.

use super::code_tab::CodeTab;
use super::{App, Frame, KeyEvent, MAIN_TABS, MouseEvent, MouseEventKind, Position, Rect, Screen, Tab};
use crate::features::code;
use crate::features::terminals::{Chip, Place, SHEET_ROWS};
use crate::screens::code_panes::{CodePanes, Keys, Step, editor_has_keys};
use crate::screens::quick_menu::{Action, Menu};
use std::path::Path;

/// The form's name in the small menu and the footer.
const FORM: &str = "new-thread form";

impl CodeTab {
    pub(super) fn with_panes<R>(&mut self, act: impl FnOnce(&mut CodePanes, &Place) -> R) -> R {
        let place = Place {
            dir: &self.dir,
            pending: false,
            chat: FORM,
        };

        act(&mut self.side, &place)
    }
}

impl App {
    /// The code tab is on the screen, nothing over it.
    pub(super) fn code_open(&self) -> bool {
        self.compose.screen == Screen::Pick
            && self.tab == Tab::Code
            && !self.threads_popup_open()
            && self.task_space.form.is_none()
            && self.overlays.modal.is_none()
            && self.overlays.menu.is_none()
            && self.overlays.ctx.is_none()
            && self.overlays.notes_panel.is_none()
    }

    /// The part of the code tab with the keys.
    pub(super) fn code_keys(&self) -> Keys {
        let place = Place {
            dir: &self.code_tab.dir,
            pending: false,
            chat: FORM,
        };

        if self.code_tab.side.terminals.has_keys(&place) {
            Keys::Terminal
        } else if self.code_form.keys {
            Keys::Chat
        } else {
            Keys::Editor
        }
    }

    /// The keys go to the editor; the form and the terminals stay on the screen.
    pub(super) fn focus_editor(&mut self) {
        self.leave_code_form();
        self.code_tab.side.terminals.leave();
        self.tabs_focus = false;
    }

    /// Another tab or a thread takes the screen: the small menu closes, the terminals wake no frame.
    pub(crate) fn leave_code(&mut self) {
        self.leave_code_form();

        self.code_tab.with_panes(|panes, place| {
            panes.close_menu();
            panes.terminals.away(place);
        });
    }

    /// The small menu's and the terminals' keys. True: taken.
    pub(super) fn code_panes_key(&mut self, key: KeyEvent) -> bool {
        if !self.code_open() {
            return false;
        }

        if self.editor_keys() && code::tab_key(&key, MAIN_TABS.len()) == Some(1) {
            self.toast(editor_has_keys(FORM), false);
            return true;
        }

        let keys = self.code_keys();
        let step = self
            .code_tab
            .with_panes(|panes, place| panes.key(&key, keys, MAIN_TABS.len(), place));

        self.code_step(step)
    }

    /// A mouse event on the small menu or the terminals. True: taken.
    pub(super) fn code_panes_mouse(&mut self, event: MouseEvent) -> bool {
        if !self.code_open() {
            return false;
        }

        let keys = self.code_keys();
        let step = self.code_tab.with_panes(|panes, place| panes.mouse(event, keys, place));

        self.code_step(step)
    }

    /// A click at AT on the top bar's chips. True: taken.
    pub(super) fn click_code_chip(&mut self, at: Position) -> bool {
        let Some(chip) = self.code_tab.side.chips.at(at) else {
            return false;
        };

        let step = if self.code_open() {
            let keys = self.code_keys();

            self.code_tab
                .with_panes(|panes, place| panes.click_chip(at, keys, place))
        } else {
            self.open_code_tab();
            self.code_tab.with_panes(|panes, place| match chip {
                Chip::Failed => panes.show_missed(place),
                Chip::Chat | Chip::Terminals => panes.show_terminals(place),
            })
        };

        self.code_step(step)
    }

    /// What STEP asks of the screen. True: taken.
    pub(super) fn code_step(&mut self, step: Step) -> bool {
        if step == Step::Pass {
            return false;
        }

        self.overlays.last_esc = None;

        match step {
            Step::Pass | Step::Taken => {}
            Step::Keys(Keys::Editor) => self.focus_editor(),
            Step::Keys(Keys::Chat) => self.open_code_form(),
            Step::Keys(Keys::Terminal) => {
                self.leave_code_form();
                self.tabs_focus = false;
            }
            Step::Draft(text) => {
                self.show_code_form();
                self.code_tab.side.back_to_terminal();
                self.paste(&text);
            }
            Step::Open(path) => self.open_output(&path),
            Step::Say(text) => self.toast(text, false),
            Step::Commands => {
                let items = self.menu_items();

                self.overlays.menu = Some(Menu::child(items, "code tab · all commands"));
            }
            Step::Letter(letter) => self.code_letter(letter),
        }

        true
    }

    /// LETTER runs its row of the whole menu; no such row: the small menu stays.
    fn code_letter(&mut self, letter: char) {
        let action = Menu::new(self.menu_items()).letter(letter);
        if action == Action::None {
            return;
        }

        self.code_tab.side.close_menu();
        self.menu_action(action);
    }

    /// The output file PATH in the editor: in the running one, else in a new one.
    fn open_output(&mut self, path: &Path) {
        let dir = self.code_tab.dir.clone();
        let shown = path.display().to_string();

        let running = code::with(&dir, |session| {
            let opens = code::remote_open(session, path, 1, &shown);
            let stays = session.touched || session.editor.open != code::Open::Restart;

            (opens, stays, session.editor.clone())
        });

        self.focus_editor();

        match running {
            Some((true, ..)) => return,
            Some((false, true, editor)) => {
                let why = code::no_remote(&editor);

                self.toast(
                    format!(
                        "{} can't take a file from here · open {shown} in it · {why}",
                        editor.name
                    ),
                    true,
                );
                return;
            }
            _ => {}
        }

        let Some(editor) = (self.code_tab.resolve)(&dir, Some((path, 1))) else {
            self.toast(code::no_editor(), true);
            return;
        };

        let area = self.code_tab.area;

        self.code_tab.auto = false;
        code::restart(&dir, editor, area.width.max(20), area.height.max(5));
    }

    /// The editor, what is beside it, the cursor of the part with the keys.
    pub(super) fn draw_code_screen(&mut self, frame: &mut Frame, area: Rect) {
        let keys = self.code_keys();

        self.code_tab
            .with_panes(|panes, place| panes.place(area, keys, SHEET_ROWS, place));

        let layout = self.code_tab.side.layout;
        let in_editor = self.draw_code_tab(frame, layout.editor);

        self.ask_code_place();
        self.code_form.regions = super::code_form::FormRegions::default();

        if !layout.chat.is_empty() {
            self.draw_code_form(frame, layout.chat, layout.editor);
        }

        let covered = !self.code_open() || self.code_tab.side.menu_open();
        let in_terminal = self
            .code_tab
            .with_panes(|panes, place| panes.terminals.draw(frame, place))
            .filter(|_| !covered);
        let cursor = in_terminal.or(in_editor);

        if let Some((at, _)) = cursor {
            frame.set_cursor_position(at);
        }

        self.send_code_cursor(cursor.map_or(0, |(_, shape)| shape));
    }

    /// The question and the small menu over the code tab.
    pub(super) fn draw_code_floats(&mut self, frame: &mut Frame) {
        if self.compose.screen != Screen::Pick || self.tab != Tab::Code {
            return;
        }

        let keys = self.code_keys();

        self.code_tab
            .with_panes(|panes, place| panes.draw_over(frame.buffer_mut(), keys, place));
    }

    /// The top bar's chips on ROW, left of RIGHT, if they fit right of LEFT.
    pub(super) fn draw_code_chips(&mut self, frame: &mut Frame, row: Rect, left: u16, right: u16) {
        let form = (self.compose.screen == Screen::Pick && self.tab == Tab::Code).then_some("new thread");

        self.code_tab
            .with_panes(|panes, place| panes.update_chips(form, row.width, place));

        // a first run has 1 thing to do
        if !self.compose.simple && left + self.code_tab.side.chips.width() <= right {
            self.code_tab.side.chips.draw(frame.buffer_mut(), right, row.y);
        }
    }

    /// The footer while the editor, a terminal or the small menu has the keys.
    pub(super) fn code_footer(&self) -> Option<(&'static str, String)> {
        let keys = self.code_keys();
        let on = self.code_tab.side.menu_open() || keys == Keys::Terminal || self.editor_keys();
        if !self.code_open() || self.tabs_focus || !on {
            return None;
        }

        let badge = match keys {
            Keys::Editor => "editor",
            Keys::Chat => "new thread",
            Keys::Terminal => "terminal",
        };

        Some((badge, self.code_tab.side.hints(keys, "alt+2-4 / F2-F4: tabs")))
    }
}

/// A press gives a pane the keys; a wheel or a move does not.
pub(super) fn is_press(event: MouseEvent) -> bool {
    matches!(event.kind, MouseEventKind::Down(_))
}
