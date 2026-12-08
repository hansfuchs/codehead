use super::{App, Constraint, Field, Frame, Layout, Line, Modifier, Paragraph, Rect, Span, Style, agents, theme};

/// An agent card: the sprite's rows, 1 empty row under it.
const CARD_ROWS: u16 = crate::ui::sprites::HEIGHT as u16 + 1;
/// The device rows the sidebar shows at most (more: they scroll with the cursor).
const DEVICE_ROWS: u16 = 6;

impl App {
    /// The sidebar in its columns on the section bg: the devices, the agents under them.
    pub(super) fn draw_task_sidebar(&mut self, frame: &mut Frame) {
        let area = self.compose.sidebar.rect;

        if area.width == 0 {
            return;
        }

        self.compose.sidebar.load_devices();
        let shown = self.compose.sidebar.shown_devices();
        let device_rows = (shown.len().max(1) as u16).min(DEVICE_ROWS);

        let [d_title, d_filter, d_rows, _, a_title, a_filter, _, cards] = Layout::vertical([
            Constraint::Length(1),
            Constraint::Length(1),
            Constraint::Length(device_rows),
            Constraint::Length(1),
            Constraint::Length(1),
            Constraint::Length(1),
            Constraint::Length(1),
            Constraint::Min(0),
        ])
        .areas(area);

        let on_devices = self.compose.field == Field::Devices;
        let on_agents = self.compose.field == Field::Agents;

        draw_title(frame, d_title, &devices_title(on_devices), on_devices);
        draw_filter(frame, d_filter, &self.compose.sidebar.device_filter, on_devices);
        draw_devices(self, frame, d_rows, &shown, on_devices);
        draw_title(
            frame,
            a_title,
            &agents_title(self.compose.picks.len(), on_agents),
            on_agents,
        );
        draw_filter(frame, a_filter, &self.compose.sidebar.agent_filter, on_agents);
        draw_agent_cards(self, frame, cards, on_agents);

        let regions = &mut self.compose.sidebar.regions;

        regions.device_filter = d_filter;
        regions.agent_filter = a_filter;
        regions.agents_area = cards;

        theme::fill(frame.buffer_mut(), area, theme::section());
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
    let keys = if focused { " · space: pick" } else { "" };

    format!("agents · {picks} picked{keys}")
}

/// The section's title band (the focused field's: accent).
fn draw_title(frame: &mut Frame, area: Rect, title: &str, focused: bool) {
    let style = if focused { theme::accent_bold() } else { theme::muted() };

    frame.render_widget(
        Paragraph::new(Span::styled(format!(" {title}"), style)).style(theme::panel()),
        area,
    );
}

/// The filter row: the typed text (the focused field: a cursor after it), else a muted hint.
fn draw_filter(frame: &mut Frame, area: Rect, filter: &str, focused: bool) {
    let icon = if focused { theme::accent() } else { theme::muted() };

    let mut spans = vec![Span::styled(" / ", icon)];

    if filter.is_empty() && !focused {
        spans.push(Span::styled("filter", theme::muted()));
    } else {
        spans.push(Span::raw(filter.to_string()));
    }

    if focused {
        spans.push(Span::styled("▏", theme::accent()));
    }

    frame.render_widget(Paragraph::new(Line::from(spans)), area);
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

/// The shown agents as cards: sprite left, name (◼ + pick order), harness · model, effort,
/// flow. The cursor (focused field): hover bg, an accent bar left. Scroll: the cursor in view.
fn draw_agent_cards(app: &mut App, frame: &mut Frame, area: Rect, focused: bool) {
    app.compose.sidebar.regions.agents.clear();

    let shown = app.shown_agents();

    if shown.is_empty() {
        let note = if app.agent_list.agents.is_empty() {
            format!("   0 agents. {} → n: new agent", crate::infra::config::menu_key().label)
        } else {
            "   0 agents match".to_string()
        };

        frame.render_widget(Paragraph::new(Span::styled(note, theme::muted())), area);
        return;
    }

    let in_view = usize::from((area.height + 1) / CARD_ROWS).max(1);
    let cursor = shown.iter().position(|&i| i == app.compose.pick_cursor).unwrap_or(0);
    let offset = scroll_to(app.compose.sidebar.agent_offset, cursor, in_view);

    app.compose.sidebar.agent_offset = offset;

    for (slot, &i) in shown.iter().skip(offset).take(in_view).enumerate() {
        let rect = Rect {
            x: area.x + 1,
            y: area.y + slot as u16 * CARD_ROWS,
            width: area.width.saturating_sub(2),
            height: CARD_ROWS - 1,
        };

        if rect.bottom() > area.bottom() {
            break;
        }

        let cur = focused && i == app.compose.pick_cursor;

        draw_agent_card(app, frame, rect, i, cur);
        app.compose.sidebar.regions.agents.push((rect, i));
    }
}

/// The 1st card in view: the offset moved the least to keep the cursor's card in view.
fn scroll_to(offset: usize, cursor: usize, in_view: usize) -> usize {
    if cursor < offset {
        cursor
    } else if cursor >= offset + in_view {
        cursor + 1 - in_view
    } else {
        offset
    }
}

fn draw_agent_card(app: &App, frame: &mut Frame, rect: Rect, i: usize, cur: bool) {
    let agent = &app.agent_list.agents[i];
    let order = app.compose.picks.iter().position(|pick| *pick == agent.name);

    // the pick order matters with 2+ picks: the 1st starts the thread, the others join
    let mark = match order {
        Some(index) if app.compose.picks.len() > 1 => Some(format!("◼ {}", index + 1)),
        Some(_) => Some("◼".to_string()),
        None => None,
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
        bg: None,
    };

    crate::ui::cards::draw(frame, rect, agent, &app.task_card_text(agent), look);

    // as the thread cards: the cursor's solid accent bar left of the card
    if cur {
        crate::ui::cards::cursor_bar(
            frame.buffer_mut(),
            Rect {
                x: rect.x - 1,
                width: 1,
                ..rect
            },
        );
    }
}
