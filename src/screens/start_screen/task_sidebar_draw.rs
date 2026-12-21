use super::{App, Constraint, Field, Frame, Layout, Line, Modifier, Paragraph, Rect, Span, Style, agents, theme};

/// An agent card: the sprite's rows, 1 empty row under it.
const CARD_ROWS: u16 = crate::ui::sprites::HEIGHT as u16 + 1;
/// The device rows the sidebar shows at most (more: they scroll with the cursor).
const DEVICE_ROWS: u16 = 6;

impl App {
    /// The shown agents under their group headings, 1 column of cards.
    fn sidebar_grid(&self, width: u16) -> crate::ui::cards::Grid {
        let mut grid = crate::ui::cards::tight_grid(&self.sidebar_groups(), width, CARD_ROWS, width);

        for (_, heading) in &mut grid.heads {
            heading.insert(0, ' ');
        }

        grid
    }

    /// The sidebar in its columns on the section bg: the devices, the agents under them.
    pub(super) fn draw_task_sidebar(&mut self, frame: &mut Frame) {
        let area = self.compose.sidebar.rect;
        if area.width == 0 {
            return;
        }

        self.compose.sidebar.load_devices();
        let shown = self.compose.sidebar.shown_devices();
        let device_rows = (shown.len().max(1) as u16).min(DEVICE_ROWS);

        let [d_title, d_filter, _, d_rows, _, agents] = Layout::vertical([
            Constraint::Length(1),
            Constraint::Length(1),
            Constraint::Length(1),
            Constraint::Length(device_rows),
            Constraint::Length(1),
            Constraint::Min(0),
        ])
        .areas(area);

        let on_devices = self.compose.field == Field::Devices;
        let on_agents = self.compose.field == Field::Agents;

        draw_title(frame, d_title, &devices_title(on_devices), on_devices);
        draw_filter(frame, d_filter, &self.compose.sidebar.device_filter, on_devices);
        draw_devices(self, frame, d_rows, &shown, on_devices);
        self.draw_agents_section(frame, agents, on_agents);
        self.compose.sidebar.regions.device_filter = d_filter;

        theme::fill(frame.buffer_mut(), area, theme::section());
    }

    /// The agents in AREA: their title, the filter, the cards.
    pub(super) fn draw_agents_section(&mut self, frame: &mut Frame, area: Rect, focused: bool) {
        let [title, filter, _, cards] = Layout::vertical([
            Constraint::Length(1),
            Constraint::Length(1),
            Constraint::Length(1),
            Constraint::Min(0),
        ])
        .areas(area);

        draw_title(frame, title, &agents_title(self.compose.picks.len(), focused), focused);
        draw_filter(frame, filter, &self.compose.sidebar.agent_filter, focused);
        draw_agent_cards(self, frame, cards, focused);

        let regions = &mut self.compose.sidebar.regions;

        regions.agent_filter = filter;
        regions.agents_area = cards;
    }
}

fn devices_title(focused: bool) -> String {
    if focused {
        "devices · space: run here".into()
    } else {
        "devices".into()
    }
}

fn agents_title(picks: usize, focused: bool) -> String {
    let keys = if focused {
        " · space: pick · ctrl+.: new agent"
    } else {
        ""
    };

    format!("agents · {picks} picked{keys}")
}

/// The section's title band (the focused field's: accent).
fn draw_title(frame: &mut Frame, area: Rect, title: &str, focused: bool) {
    let style = if focused { theme::accent_bold() } else { theme::muted() };
    let title = theme::fit_hints(title, area.width.saturating_sub(1));

    frame.render_widget(
        Paragraph::new(Span::styled(format!(" {title}"), style)).style(theme::panel()),
        area,
    );
}

/// The filter row: the typed text (the focused field: a cursor after it), else a muted hint.
fn draw_filter(frame: &mut Frame, area: Rect, filter: &str, focused: bool) {
    let look = crate::ui::filter_row::Look {
        focused,
        hint: "type to search",
        matches: "type to search",
        ..Default::default()
    };

    crate::ui::filter_row::draw_text(frame, area, filter, &look);
}

/// 1 row per shown device: ◉ the one the thread runs on; the cursor row of the focused field.
fn draw_devices(app: &mut App, frame: &mut Frame, area: Rect, shown: &[usize], focused: bool) {
    let sidebar = &mut app.compose.sidebar;

    sidebar.regions.devices.clear();

    if shown.is_empty() {
        frame.render_widget(Paragraph::new(Span::styled("   0 devices match", theme::muted())), area);
        return;
    }

    let cursor = shown.iter().position(|&i| i == sidebar.device_cursor).unwrap_or(0);
    let skip = (cursor + 1).saturating_sub(usize::from(area.height));

    for (row, &i) in shown.iter().skip(skip).take(usize::from(area.height)).enumerate() {
        let rect = Rect {
            y: area.y + row as u16,
            height: 1,
            ..area
        };
        let device = &sidebar.devices()[i];

        frame.render_widget(Paragraph::new(device_line(device, sidebar.picked(device))), rect);

        if focused && i == sidebar.device_cursor {
            theme::cursor_row(frame.buffer_mut(), rect);
        }

        sidebar.regions.devices.push((rect, i));
    }
}

fn device_line(device: &crate::domain::devices::Device, picked: bool) -> Line<'static> {
    let (mark, name) = if picked {
        (
            Span::styled(" ◉ ", theme::accent()),
            Span::styled(device.name.clone(), theme::bold()),
        )
    } else {
        (Span::styled(" ○ ", theme::muted()), Span::raw(device.name.clone()))
    };

    let mut spans = vec![mark, name, Span::styled(format!("  {}", device.detail), theme::muted())];

    if device.default {
        spans.push(Span::styled(" · default", theme::muted()));
    }

    Line::from(spans)
}

/// The shown agents as cards under their harness: sprite left, name (+ pick order), harness · model, effort, sequence.
/// Picked: the card on a tint of the agent color; the cursor (focused field): the name on the
/// accent pill. Scroll: the cursor in view.
fn draw_agent_cards(app: &mut App, frame: &mut Frame, area: Rect, focused: bool) {
    app.compose.sidebar.regions.agents.clear();

    let shown = app.shown_agents();

    if shown.is_empty() {
        let note = if app.agent_list.agents.is_empty() {
            format!(
                "   0 agents. {} → n: new agent",
                crate::infra::config::quick_key().label
            )
        } else {
            "   0 agents match".to_string()
        };

        frame.render_widget(Paragraph::new(Span::styled(note, theme::muted())), area);
        return;
    }

    let grid = app.sidebar_grid(area.width);
    let cursor = app.compose.pick_cursor;
    let top = grid
        .places
        .iter()
        .find(|place| place.0 == cursor)
        .map_or(0, |place| place.2);
    let offset = crate::ui::cards::scroll(
        &grid,
        top,
        CARD_ROWS,
        app.compose.sidebar.agent_offset,
        usize::from(area.height),
    );

    let plans = Some(app.agent_list.plans.as_slice());

    let cards = crate::ui::cards::draw_grid(frame, area, &grid, CARD_ROWS, offset, plans, |frame, rect, i| {
        draw_agent_card(app, frame, card_of(rect), i, focused && i == cursor);
    });

    app.compose.sidebar.agent_offset = offset;
    app.compose.sidebar.regions.agents = cards.into_iter().map(|(rect, i)| (card_of(rect), i)).collect();
}

/// The card in its cell RECT of the grid: 1 column each side, 0 empty row under it.
fn card_of(rect: Rect) -> Rect {
    Rect {
        x: rect.x + 1,
        width: rect.width.saturating_sub(2),
        height: rect.height - 1,
        ..rect
    }
}

fn draw_agent_card(app: &App, frame: &mut Frame, rect: Rect, i: usize, cur: bool) {
    let agent = &app.agent_list.agents[i];
    let order = app.compose.picks.iter().position(|pick| *pick == agent.name);

    // the pick order matters with 2+ picks: the 1st starts the thread, the others join
    let mark = match order {
        Some(index) if app.compose.picks.len() > 1 => Some((index + 1).to_string()),
        _ => None,
    };

    let color = agents::color(agent.color.as_deref());

    let look = crate::ui::cards::Look {
        cur,
        lit: order.is_some(),
        pad: false,
        state: if order.is_some() {
            crate::domain::avatar::Status::Working
        } else {
            crate::domain::avatar::Status::Idle
        },
        title: mark.map(|mark| Span::styled(mark, Style::default().fg(color).add_modifier(Modifier::BOLD))),
    };

    crate::ui::cards::draw(frame, rect, agent, &app.task_card_text(agent), look);
}
