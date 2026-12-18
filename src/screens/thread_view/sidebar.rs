//! The thread view's sidebar on every tab (wide + tall screens; alt+t hides and shows it): the threads on top (a thread list: a
//! click on it gives it the keys, a click on a card opens the thread), below
//! them the agents of this thread as cards in a column, the tokens box at the bottom. Smaller screens: 0 sidebar,
//! 0 agents, 0 tokens box; alt+t opens the threads as a box (`threads_overlay`).

use super::{
    Exit, Frame, KeyCode, KeyEvent, MouseEvent, MouseEventKind, Paragraph, Position, Rect, Region, View, header_rows,
    theme,
};
use crate::features::thread_list::{self, ThreadList};
use crate::ui::thread_card::Card as ThreadCard;

/// Rows of an agent card + the gap below it.
const CARD_ROWS: u16 = crate::ui::sprites::HEIGHT as u16 + 1;
/// The agents + tokens take max. this share of the sidebar's rows (the threads: the rest).
const AGENTS_SHARE: (u16, u16) = (2, 3);
/// Rows the thread list needs: its filter, its 4 tab rows, 1 card.
const LIST_ROWS: u16 = 10;

#[derive(Default)]
pub(super) struct Sidebar {
    /// The sidebar as drawn (0 width: off).
    rect: Rect,
    /// The threads: filter, tabs, cards (made on the 1st draw).
    pub(super) list: Option<ThreadList>,
    /// The list as drawn.
    list_rect: Rect,
    /// The list has the keys (a click on it; esc or a click out of it: the prompt again).
    pub(super) keys: bool,
    /// The region that had the keys before the sidebar: a hide and esc give them back.
    pub(super) before: Option<Region>,
    /// Why the last draw had 0 room for the threads.
    pub(super) blocked: Option<String>,
}

impl Sidebar {
    pub(super) fn shown(&self) -> bool {
        self.rect.width > 0
    }

    /// The thread list is on screen: tab reaches it.
    pub(super) fn has_list(&self) -> bool {
        self.list_rect.height > 0
    }

    pub(super) fn list_rect(&self) -> Rect {
        self.list_rect
    }

    /// The thread list of thread ID, made on its 1st use.
    pub(super) fn list_of(&mut self, id: &str) -> &mut ThreadList {
        self.list
            .get_or_insert_with(|| ThreadList::new(thread_list::Mode::Switch, Some(id.to_string()), None, Vec::new()))
    }

    /// AREA short of the sidebar's columns and the gap right of them (FITS; else AREA, 0 sidebar).
    pub(super) fn split(&mut self, area: Rect, fits: bool) -> Rect {
        if !fits {
            self.rect = Rect::default();
            self.list_rect = Rect::default();
            return area;
        }

        // 0 divider: the sidebar's solid bg ends 1 empty column left of the content
        let width = crate::ui::sidebar::width(area.width);

        self.rect = Rect { width, ..area };

        Rect {
            x: area.x + width + 1,
            width: area.width - width - 1,
            ..area
        }
    }
}

impl View {
    /// alt+t: a window with 0 room for the sidebar gets the list as a box. On screen, the sidebar goes for the session (its keys back where they were); else it
    /// shows, the keys in its threads, the cursor on this one.
    pub(super) fn toggle_sidebar(&mut self) {
        // the edit form of a thread keeps the keys
        if self.sidebar.list.as_ref().is_some_and(ThreadList::editing) {
            return;
        }

        self.stream.dirty = true;

        let keys = self.sidebar.keys || self.agents.agents_focus.is_some();

        if keys {
            self.leave_sidebar();
        }

        if keys || self.sidebar.shown() {
            self.put_sidebar_away();
            crate::ui::sidebar::hide();
            return;
        }

        if self.sidebar.blocked.is_some() {
            self.open_threads_overlay();
            return;
        }

        crate::ui::sidebar::show();

        if let Some(list) = self.sidebar.list.as_mut() {
            list.cursor_to_here();
        }

        self.set_region(Region::Threads);
    }

    /// 0 sidebar on screen: 0 agent cards, tokens box and thread rows to click.
    fn put_sidebar_away(&mut self) {
        self.sidebar.rect = Rect::default();
        self.sidebar.list_rect = Rect::default();
        self.cost_box.rect = Rect::default();
        self.sidebar.list.iter_mut().for_each(ThreadList::put_away);
        self.agents.slots.borrow_mut().clear();
        self.agents.flow_slots.borrow_mut().clear();
        self.agents.cards.borrow_mut().clear();
    }

    /// Why the window has 0 room for the sidebar, as a toast; false: it has room.
    pub(super) fn toast_blocked(&mut self) -> bool {
        let Some(why) = self.sidebar.blocked.clone() else {
            return false;
        };

        self.toast(why);

        true
    }

    /// The sidebar in its columns. The expanded tokens box takes rows of the thread list (the
    /// list keeps 1 row at least).
    pub(super) fn draw_sidebar(&mut self, frame: &mut Frame) {
        let rect = self.sidebar.rect;

        if rect.width == 0 {
            self.put_sidebar_away();
            return;
        }

        let (harnesses, members) = (self.member_harnesses(), self.agents.members.len());

        // 1 empty row under the box's rows
        let compact =
            (header_rows(harnesses, members) - 1).max(crate::features::cost::box_rows(harnesses, members) + 1);

        // expanded: 1 empty row over the box's rows too, as the compact box has
        let expanded = self.expanded_cost_rows(rect.width - 4).map(|rows| rows + 2);
        let pad = u16::from(expanded.is_some());
        let cards = 2 + self.agents.order.len() as u16 * CARD_ROWS + 1;
        let share = rect.height * AGENTS_SHARE.0 / AGENTS_SHARE.1;

        let most = if expanded.is_some() {
            share.max(rect.height.saturating_sub(LIST_ROWS + 1))
        } else {
            share
        };

        let agents_rows = (cards + expanded.unwrap_or(compact).max(compact)).min(most);
        let cost_rows = expanded.map_or(compact, |rows| rows.min(agents_rows.saturating_sub(cards)).max(compact));
        let threads = Rect {
            height: rect.height - agents_rows,
            ..rect
        };
        let agents = Rect {
            y: threads.bottom(),
            height: agents_rows,
            ..rect
        };

        self.draw_threads(frame, threads);
        let cost = Rect {
            x: rect.x + 2,
            y: agents.bottom().saturating_sub(cost_rows) + pad,
            width: rect.width - 4,
            height: cost_rows.saturating_sub(1 + pad),
        };

        self.draw_agent_cards(
            frame,
            Rect {
                height: cost.y.saturating_sub(1 + pad + agents.y),
                ..agents
            },
        );
        crate::ui::sidebar::title(
            frame,
            Rect {
                y: cost.y - 1 - pad,
                ..agents
            },
            "tokens",
            false,
        );
        super::draw_header_cost::draw_cost(self, frame, cost);
        theme::fill(frame.buffer_mut(), rect, theme::section());
    }

    /// The threads: the menu's thread list (its filter, its tabs, its cards, the counts of
    /// the cards above + below) below the title.
    fn draw_threads(&mut self, frame: &mut Frame, area: Rect) {
        let tick = self.tick();
        let roster: Vec<String> = self.agents.roster.iter().map(|agent| agent.name.clone()).collect();
        let sidebar = &mut self.sidebar;

        crate::ui::sidebar::title(frame, area, "threads", sidebar.keys);
        sidebar.list_rect = Rect {
            x: area.x + 1,
            y: area.y + 1,
            width: area.width - 2,
            height: area.height.saturating_sub(1),
        };

        if sidebar.list_rect.height < LIST_ROWS {
            self.block_threads();
            return;
        }

        let keys = sidebar.keys;
        let rect = sidebar.list_rect;
        let list = sidebar.list_of(&self.id);

        list.roster = roster;
        list.cards_at = thread_list::CardsAt::Flush;
        list.poll(true);

        list.keys = if keys {
            thread_list::Keys::Held
        } else {
            thread_list::Keys::Away
        };

        list.draw(frame, rect, tick);
    }

    /// 0 rows for the threads: their key says why, the keys they had go back.
    fn block_threads(&mut self) {
        let why = "the agents fill the sidebar · more window rows: the threads too";

        self.sidebar.list_rect = Rect::default();
        self.sidebar.blocked = Some(why.into());

        if self.sidebar.keys {
            self.leave_sidebar();
            self.toast(why);
        }
    }

    /// The agents of the thread, 1 card per `CARD_ROWS` (as many as AREA holds): their sprite
    /// slots and flow lines.
    fn draw_agent_cards(&mut self, frame: &mut Frame, area: Rect) {
        crate::ui::sidebar::title(frame, area, "agents", false);

        // 1 empty row below the title
        let sprite = Rect {
            x: area.x + 1,
            y: area.y + 2,
            width: crate::ui::sprites::WIDTH as u16,
            height: crate::ui::sprites::HEIGHT as u16,
        };
        let slots: Vec<(String, Rect)> = self
            .agents
            .order
            .iter()
            .zip((sprite.y..).step_by(usize::from(CARD_ROWS)))
            .take_while(|(_, y)| y + sprite.height <= area.bottom())
            .map(|(name, y)| (name.clone(), Rect { y, ..sprite }))
            .collect();

        let cards: Vec<(String, Rect)> = slots
            .iter()
            .map(|(name, slot)| {
                let rect = Rect {
                    width: area.width - 2,
                    ..*slot
                };

                (name.clone(), rect)
            })
            .collect();

        for (name, rect) in &cards {
            let card = self.card(name);
            let lines = crate::ui::sprites::lines_as(&card.sprite, card.color, self.avatar_status(name), card.side);

            frame.render_widget(Paragraph::new(lines), *rect);
        }

        let flow_slots = slots
            .iter()
            .filter(|(name, _)| {
                self.flowbars
                    .iter()
                    .any(|flow| flow.agent == *name && flow.state.is_some())
            })
            .map(|(name, slot)| (name.clone(), flow_line(*slot, area)))
            .collect();

        *self.agents.slots.borrow_mut() = slots;
        *self.agents.flow_slots.borrow_mut() = flow_slots;
        *self.agents.cards.borrow_mut() = cards;
    }

    /// The sidebar's mouse: the thread list takes its events (a click on a card opens the
    /// thread) and the keys; a click out of the list gives the keys back. True: the event was
    /// the sidebar's.
    pub(super) fn mouse_sidebar(&mut self, event: MouseEvent, at: Position, click: bool) -> bool {
        let on_list = self.sidebar.list_rect.contains(at);

        if click && on_list {
            self.set_region(Region::Threads);
        } else if click {
            self.sidebar.keys = false;
        }

        if !self.sidebar.rect.contains(at) {
            return false;
        }

        let Some(list) = self.sidebar.list.as_mut().filter(|_| on_list) else {
            return true;
        };

        let out = list.mouse(event);

        self.mouse_exit = self.sidebar_out(out);

        true
    }

    /// The thread actions dropdown, right of the sidebar: a left click on it runs the action; a
    /// click off it closes it. True: the click was the dropdown's.
    pub(super) fn mouse_sidebar_actions(&mut self, event: MouseEvent, at: Position) -> bool {
        if !matches!(event.kind, MouseEventKind::Down(_)) || self.overlay_open() {
            return false;
        }

        let Some(list) = self.sidebar.list.as_mut() else {
            return false;
        };
        if !list.takes_click(at) {
            return false;
        }

        if crate::ui::context_menu::is_click(event) {
            return true;
        }

        let out = list.mouse(event);

        self.mouse_exit = self.sidebar_out(out);

        true
    }

    /// A right click on the thread list: the list takes the keys, the card's actions open.
    pub(super) fn context_sidebar(&mut self, event: MouseEvent, at: Position) -> bool {
        if !self.sidebar.rect.contains(at) {
            return false;
        }

        let Some(list) = self
            .sidebar
            .list
            .as_mut()
            .filter(|_| self.sidebar.list_rect.contains(at))
        else {
            return true;
        };

        let out = list.mouse(event);

        self.set_region(Region::Threads);
        self.mouse_exit = self.sidebar_out(out);

        true
    }

    /// A key while the thread list has the keys: esc clears the filter, then the picks, else gives the keys back, the list's keys filter,
    /// move, open. Other keys: the view's.
    pub(super) fn key_sidebar(&mut self, key: KeyEvent) -> Option<bool> {
        if !self.sidebar.keys || self.menu.is_some() {
            return None;
        }

        let list = self.sidebar.list.as_mut()?;

        // esc: the filter and the picks off first, then the keys back
        if key.code == KeyCode::Esc && !list.holds_esc() {
            self.leave_sidebar();
            return Some(false);
        }

        // tab / shift+tab: on to the next region (the prompt, …)
        if let Some(step) = tab_step(key.code).filter(|_| !list.modal()) {
            self.cycle(step);
            return Some(false);
        }

        match list.key(key) {
            thread_list::Out::Pass => None,
            out => Some(self.sidebar_out(out)),
        }
    }

    /// What the thread list's OUT means for the view. True: the view ends (another thread, the
    /// start screen).
    pub(super) fn sidebar_out(&mut self, out: thread_list::Out) -> bool {
        match out {
            thread_list::Out::Open(card) => self.open_sidebar_thread(*card),
            thread_list::Out::Home => {
                self.exit = Exit::Back;
                true
            }
            thread_list::Out::None | thread_list::Out::Context | thread_list::Out::Pass | thread_list::Out::Up => false,
        }
    }

    pub(super) fn open_sidebar_thread(&mut self, card: ThreadCard) -> bool {
        if card.id == self.id {
            return false;
        }

        self.exit = Exit::Open {
            id: card.id.clone(),
            dir: card.dir.clone().unwrap_or_else(|| self.cwd.clone()),
            title: card.title,
            note: String::new(),
        };
        true
    }
}

/// The flow line of the card with its sprite in SLOT: the card's last row, right of the sprite.
fn flow_line(slot: Rect, area: Rect) -> Rect {
    Rect {
        x: slot.right(),
        y: slot.y + 3,
        width: (area.right() - 1).saturating_sub(slot.right()),
        height: 1,
    }
}

/// Tab: 1 region on, shift+tab: 1 back.
fn tab_step(code: KeyCode) -> Option<isize> {
    match code {
        KeyCode::Tab => Some(1),
        KeyCode::BackTab => Some(-1),
        _ => None,
    }
}
