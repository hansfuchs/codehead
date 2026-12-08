//! The new-thread sidebar: left of the form on a wide screen, the devices (where the thread runs)
//! over the agents (who works on it), each with its fuzzy filter. A narrow screen: the agents
//! grid of the form, the settings' device.

use super::{App, Field, KeyCode, KeyEvent, KeyModifiers, MouseEvent, MouseEventKind, Position, Rect, Screen};
use crate::domain::devices::{self, Device};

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
        if area.width < FITS {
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

        (0..self.agent_list.agents.len())
            .filter(|&i| crate::ui::cards::matches(&self.agent_list.agents[i], filter))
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

        match key.code {
            KeyCode::Up if plain => self.sidebar_move(devices, -1),
            KeyCode::Down if plain => self.sidebar_move(devices, 1),
            KeyCode::Char(' ') if devices => self.compose.sidebar.pick_device(self.compose.sidebar.device_cursor),
            KeyCode::Char(' ') => self.toggle_pick(),
            KeyCode::Enter if plain => self.go_field(1),
            KeyCode::Esc => return self.clear_sidebar_filter(devices),
            KeyCode::Backspace => {
                self.sidebar_filter(devices).pop();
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
            self.sidebar_step(false, delta);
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
    fn sidebar_move(&mut self, devices: bool, delta: isize) {
        if !self.sidebar_step(devices, delta) {
            self.go_field(delta);
        }
    }

    /// The cursor of the devices (DEVICES) or the agents DELTA shown rows on. False: past an end.
    fn sidebar_step(&mut self, devices: bool, delta: isize) -> bool {
        let shown = self.sidebar_shown(devices);
        let at = shown.iter().position(|&i| i == self.sidebar_cursor(devices));

        let next = match at {
            Some(at) => at as isize + delta,
            None => 0,
        };

        let Some(&i) = usize::try_from(next).ok().and_then(|next| shown.get(next)) else {
            return false;
        };

        self.set_sidebar_cursor(devices, i);

        true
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
