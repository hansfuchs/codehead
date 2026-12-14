//! The new-thread sidebar: left of the form on a wide screen, the devices (where the thread runs)
//! over the agents (who works on it), each with its fuzzy filter. A narrow screen: the agents
//! grid of the form, the settings' device.

use super::{App, Field, KeyCode, KeyEvent, KeyModifiers, MouseEvent, MouseEventKind, Position, Rect, Screen};
use crate::domain::devices::{self, Device};
use crate::ui::sidebar_nav::Move;

/// The sidebar's columns.
pub(super) const SIDEBAR_WIDTH: u16 = 38;
/// The empty columns between the sidebar's bg and the form.
const GAP: u16 = 2;
/// The form keeps 80 columns at least next to the sidebar.
const FITS: u16 = SIDEBAR_WIDTH + GAP + 80;

#[derive(Default)]
pub(super) struct TaskSidebar {
    /// Read on the 1st draw (the settings, the provider scripts).
    pub(super) devices: Option<Vec<Device>>,
    /// The owner's device: a tier label. None: the settings' tier.
    pub(super) device: Option<String>,
    pub(super) device_cursor: usize,
    pub(super) device_filter: String,
    pub(super) agent_filter: String,
    /// The 1st agent card in view: an index into the shown agents.
    pub(super) agent_offset: usize,
    /// 0 width: hidden.
    pub(super) rect: Rect,
    pub(super) regions: SidebarRegions,
    /// The field the last tab / → out of the sidebar left: the next ← / shift+tab's. None: the
    /// agents, the cursor on the 1st picked agent, else the 1st.
    pub(super) exit: Option<Field>,
    /// The field with the keys before ctrl+p showed the sidebar: ctrl+p again gives them back.
    pub(super) before: Option<Field>,
}

/// Where the last draw put the sidebar's rows (the mouse).
#[derive(Default)]
pub(super) struct SidebarRegions {
    pub(super) device_filter: Rect,
    pub(super) agent_filter: Rect,
    /// (row, index into the devices).
    pub(super) devices: Vec<(Rect, usize)>,
    /// (card, index into the agents).
    pub(super) agents: Vec<(Rect, usize)>,
    pub(super) agents_area: Rect,
}

impl TaskSidebar {
    pub(super) fn shown(&self) -> bool {
        self.rect.width > 0
    }

    /// A filter holds text: esc clears it, 0 esc esc.
    pub(super) fn typed(&self) -> bool {
        self.shown() && !(self.device_filter.is_empty() && self.agent_filter.is_empty())
    }

    pub(super) fn load_devices(&mut self) {
        self.devices.get_or_insert_with(devices::load);
    }

    pub(super) fn devices(&self) -> &[Device] {
        self.devices.as_deref().unwrap_or_default()
    }

    /// The devices the filter matches: indexes into the devices.
    pub(super) fn shown_devices(&self) -> Vec<usize> {
        (0..self.devices().len())
            .filter(|&i| self.devices()[i].matches(&self.device_filter))
            .collect()
    }

    /// The thread runs on DEVICE: the owner's pick, else the settings' tier.
    pub(super) fn picked(&self, device: &Device) -> bool {
        match &self.device {
            Some(label) => *label == device.tier.label(),
            None => device.default,
        }
    }

    /// Device I runs the thread (the settings' tier: 0 own pick).
    pub(super) fn pick_device(&mut self, i: usize) {
        let Some(device) = self.devices().get(i) else {
            return;
        };

        self.device = (!device.default).then(|| device.tier.label());
        self.device_cursor = i;
    }

    /// AREA short of the sidebar and the gap right of it (wide enough; else AREA, 0 sidebar).
    pub(super) fn split(&mut self, area: Rect) -> Rect {
        if area.width < FITS || crate::ui::sidebar::hidden() {
            self.rect = Rect::default();
            return area;
        }

        self.rect = Rect {
            width: SIDEBAR_WIDTH,
            ..area
        };

        Rect {
            x: area.x + SIDEBAR_WIDTH + GAP,
            width: area.width - SIDEBAR_WIDTH - GAP,
            ..area
        }
    }
}

impl App {
    /// The agents the sidebar's filter matches: indexes into the agents.
    pub(super) fn shown_agents(&self) -> Vec<usize> {
        let filter = &self.compose.sidebar.agent_filter;
        let space = self.thread_space();

        (0..self.agent_list.agents.len())
            .filter(|&i| crate::ui::cards::matches(&self.agent_list.agents[i], filter))
            .filter(|&i| crate::domain::spaces::meet(self.agent_list.agents[i].space.as_deref(), space.as_deref()))
            .collect()
    }

    /// The sidebar has esc: a filter to clear.
    pub(super) fn sidebar_holds_esc(&self) -> bool {
        self.compose.screen == Screen::Compose && self.compose.sidebar.typed()
    }

    /// The keys of the sidebar's fields: ↑↓ the rows (past the ends: the next field), space a
    /// pick, text the field's filter, esc clears it. True: the key was the sidebar's.
    pub(super) fn sidebar_key(&mut self, key: KeyEvent) -> bool {
        let devices = match self.compose.field {
            Field::Devices => true,
            Field::Agents if self.compose.sidebar.shown() => false,
            _ => return false,
        };

        let plain = !key
            .modifiers
            .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT | KeyModifiers::SUPER);

        if let Some(step) = self.sidebar_step_of(devices, &key) {
            return self.sidebar_go(devices, step);
        }

        match key.code {
            KeyCode::Char(' ') if devices => self.compose.sidebar.pick_device(self.compose.sidebar.device_cursor),
            KeyCode::Char(' ') => self.toggle_pick(),
            KeyCode::Enter if plain => self.go_field(1),
            KeyCode::Esc => return self.clear_sidebar_filter(devices),
            KeyCode::Backspace | KeyCode::Char('u' | 'w')
                if crate::ui::textarea::delete_key(self.sidebar_filter(devices), &key) =>
            {
                self.sidebar_follow(devices);
            }
            KeyCode::Char(typed) if plain => {
                self.sidebar_filter(devices).push(typed);
                self.sidebar_follow(devices);
            }
            _ => return false,
        }

        true
    }

    /// The sidebar's mouse: a click on a device picks it, on an agent toggles it, on a filter
    /// gives it the keys; the wheel over the agents moves their cursor. True: the event was the
    /// sidebar's.
    pub(super) fn sidebar_mouse(&mut self, event: MouseEvent, at: Position, down: bool) -> bool {
        let sidebar = &self.compose.sidebar;
        if !sidebar.rect.contains(at) {
            return false;
        }

        let device = sidebar
            .regions
            .devices
            .iter()
            .find(|(rect, _)| rect.contains(at))
            .map(|&(_, i)| i);
        let agent = sidebar
            .regions
            .agents
            .iter()
            .find(|(rect, _)| rect.contains(at))
            .map(|&(_, i)| i);
        let on_agents = sidebar.regions.agents_area.contains(at) || sidebar.regions.agent_filter.contains(at);
        let on_devices = sidebar.regions.device_filter.contains(at) || device.is_some();

        let delta = match event.kind {
            MouseEventKind::ScrollUp => -1,
            MouseEventKind::ScrollDown => 1,
            _ => 0,
        };

        if delta != 0 && on_agents {
            self.compose.field = Field::Agents;
            self.sidebar_wheel(delta);
            return true;
        }

        if down && on_devices {
            self.compose.field = Field::Devices;
        } else if down && on_agents {
            self.compose.field = Field::Agents;
        }

        if let Some(i) = device.filter(|_| down) {
            self.compose.sidebar.pick_device(i);
        }

        if let Some(i) = agent.filter(|_| down) {
            self.compose.pick_cursor = i;
            self.toggle_pick();
        }

        true
    }

    /// ↑↓ DELTA rows in the devices (DEVICES) or the agents; past an end: the next field.
    /// The sidebar move of KEY on the shown devices (DEVICES) or agents.
    fn sidebar_step_of(&self, devices: bool, key: &KeyEvent) -> Option<Move> {
        let shown = self.sidebar_shown(devices);
        let at = shown
            .iter()
            .position(|&i| i == self.sidebar_cursor(devices))
            .unwrap_or(0);

        crate::ui::sidebar_nav::key(key, at, shown.len(), crate::ui::sidebar_nav::Letters::Off)
    }

    /// STEP on the devices (DEVICES) or the agents. False: the key stays unhandled (← →).
    fn sidebar_go(&mut self, devices: bool, step: Move) -> bool {
        match step {
            Move::Past(up) => self.go_field(if up { -1 } else { 1 }),
            Move::Row(row) => self.sidebar_row(devices, row),
            Move::Open => self.leave_sidebar(),
            Move::Section(_) | Move::Fold => return false,
        }

        true
    }

    /// ← / shift+tab into the sidebar: the field of the last tab / → out, else the agents with
    /// the cursor on the 1st picked agent, else the 1st agent.
    pub(super) fn enter_sidebar(&mut self) {
        if let Some(field) = self.compose.sidebar.exit {
            self.compose.field = field;
            return;
        }

        self.compose.field = Field::Agents;
        let shown = self.shown_agents();
        let picked = shown
            .iter()
            .find(|&&i| self.compose.picks.contains(&self.agent_list.agents[i].name));

        if let Some(&i) = picked.or(shown.first()) {
            self.compose.pick_cursor = i;
        }
    }

    /// ctrl+p: the sidebar on / off. On (the new-thread form): the sidebar takes the keys; off:
    /// the keys go back to the field that had them before (else the form's 1st field).
    pub(super) fn toggle_sidebar(&mut self) {
        crate::ui::sidebar::toggle();
        let before = self.compose.sidebar.before.take();

        if self.compose.screen != Screen::Compose {
            return;
        }

        if !crate::ui::sidebar::hidden() {
            self.compose.sidebar.before = Some(self.compose.field);
            self.enter_sidebar();
            return;
        }

        if !in_sidebar(self.compose.field) {
            return;
        }

        self.leave_sidebar();

        if let Some(field) = before.filter(|field| !in_sidebar(*field)) {
            self.compose.field = field;
        }
    }

    /// Tab / → out of the sidebar: its field kept for the next ← / shift+tab, the keys on the
    /// form's 1st field.
    pub(super) fn leave_sidebar(&mut self) {
        self.compose.sidebar.exit = Some(self.compose.field);

        if let Some(field) = self.fields().into_iter().find(|field| !in_sidebar(*field)) {
            self.compose.field = field;
        }
    }

    /// The cursor on shown row ROW of the devices (DEVICES) or the agents.
    fn sidebar_row(&mut self, devices: bool, row: usize) {
        if let Some(&i) = self.sidebar_shown(devices).get(row) {
            self.set_sidebar_cursor(devices, i);
        }
    }

    /// The wheel over the agents: 1 row per DELTA sign, stopped at the ends (0 field change).
    fn sidebar_wheel(&mut self, delta: isize) {
        let code = if delta < 0 { KeyCode::Up } else { KeyCode::Down };

        if let Some(Move::Row(row)) = self.sidebar_step_of(false, &KeyEvent::new(code, KeyModifiers::NONE)) {
            self.sidebar_row(false, row);
        }
    }

    /// After a filter change: the cursor on a shown row (the 1st), the cards from the top.
    fn sidebar_follow(&mut self, devices: bool) {
        let shown = self.sidebar_shown(devices);

        if !shown.contains(&self.sidebar_cursor(devices))
            && let Some(&first) = shown.first()
        {
            self.set_sidebar_cursor(devices, first);
        }

        if !devices {
            self.compose.sidebar.agent_offset = 0;
        }
    }

    fn clear_sidebar_filter(&mut self, devices: bool) -> bool {
        let filter = self.sidebar_filter(devices);
        let typed = !filter.is_empty();

        filter.clear();
        typed
    }

    fn sidebar_filter(&mut self, devices: bool) -> &mut String {
        if devices {
            &mut self.compose.sidebar.device_filter
        } else {
            &mut self.compose.sidebar.agent_filter
        }
    }

    fn sidebar_shown(&self, devices: bool) -> Vec<usize> {
        if devices {
            self.compose.sidebar.shown_devices()
        } else {
            self.shown_agents()
        }
    }

    fn sidebar_cursor(&self, devices: bool) -> usize {
        if devices {
            self.compose.sidebar.device_cursor
        } else {
            self.compose.pick_cursor
        }
    }

    fn set_sidebar_cursor(&mut self, devices: bool, i: usize) {
        if devices {
            self.compose.sidebar.device_cursor = i;
        } else {
            self.compose.pick_cursor = i;
        }
    }
}

/// FIELD lies in the sidebar (devices, agents, drafts).
fn in_sidebar(field: Field) -> bool {
    matches!(field, Field::Devices | Field::Agents | Field::Drafts)
}
