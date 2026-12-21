use super::{Color, Colors, Modifier, Row, Span, Style, Thread, clock, markdown, theme};

/// The rows of an agent's ask for a harness it lacks (`needs_harness` in TEXT): what it needs,
/// the roster's agents on it. LEAD opens each row (a bubble's bar). Empty: 0 such ask.
pub(super) fn needs_harness_rows(
    text: &str,
    agent: &str,
    roster: &[(String, String)],
    width: usize,
    lead: &[Span<'static>],
) -> Vec<Row> {
    let Some((harness, what)) = super::needs_harness(text) else {
        return Vec::new();
    };

    let label = crate::engine::harnesses::get(&harness).map_or(harness.as_str(), |known| known.label);

    let what = if what.is_empty() {
        String::new()
    } else {
        format!(" for {what}")
    };

    // on the harness, any account
    let capable: Vec<&(String, String)> = roster
        .iter()
        .filter(|(name, on)| name != agent && crate::engine::accounts::harness_of_key(on) == harness)
        .collect();

    let list = if capable.is_empty() {
        "none".to_string()
    } else {
        capable
            .iter()
            .map(|(name, _)| format!("@{name}"))
            .collect::<Vec<_>>()
            .join(", ")
            + " · @agent → + adds it"
    };

    let attention = theme::fg(theme::pal().attention());
    let mut pre = lead.to_vec();
    let mut indent = lead.to_vec();

    pre.push(Span::styled("● ", attention));
    indent.push(Span::raw("  "));
    let mut rows = markdown::plain_hanging(
        &format!("{agent} needs a {label} agent{what}."),
        width,
        attention,
        &pre,
        &indent,
    );

    rows.extend(markdown::plain(
        &format!("Agents on {label}: {list}"),
        width,
        theme::muted(),
        &indent,
    ));

    rows
}

/// The title of THREAD's 1st open ask: its agent (in its color) and what it wants, in EDGE.
pub(super) fn ask_title(thread: &Thread, agent_color: Color, edge: Style) -> Vec<Span<'static>> {
    let Some(open_ask) = thread.asks.first() else {
        return Vec::new();
    };

    let more = match thread.asks.len() {
        0 | 1 => String::new(),
        count => format!(" · {} more waiting", count - 1),
    };

    let what =
        if open_ask.tool == crate::engine::flows::run::WAIT_TOOL || open_ask.tool == crate::domain::chat::SPACE_TOOL {
            "waits on you"
        } else if open_ask.questions().is_empty() {
            "asks to run"
        } else {
            "asks"
        };

    vec![
        Span::styled(
            open_ask.agent.clone(),
            Style::default().fg(agent_color).add_modifier(Modifier::BOLD),
        ),
        Span::styled(format!(" {what}{more}"), edge),
    ]
}
pub(super) fn color_of(colors: &Colors, name: &str) -> Color {
    colors.get(name).copied().unwrap_or(theme::pal().accent)
}
pub(super) fn badge(name: &str, color: Color, ts: u64) -> Vec<Span<'static>> {
    vec![
        Span::styled(
            format!(" {name} "),
            Style::default()
                .bg(color)
                .fg(theme::pal().on_accent)
                .add_modifier(Modifier::BOLD),
        ),
        Span::styled(format!(" {}", clock(ts)), theme::muted()),
    ]
}
