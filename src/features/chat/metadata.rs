use super::{
    Color, Colors, Fold, Item, Line, Modifier, Row, Span, Style, Thoughts, Thread, UnicodeWidthStr, clock, countdown,
    markdown, theme, usage_limit,
};

/// The rows of AGENT's note TEXT in COLOR, an error note's hints after them. TEXT that fits 1
/// row of WIDTH: `● agent text`. Else `● agent` alone, every row of TEXT under the agent's name.
pub(super) fn note_rows(
    thread: &Thread,
    item: &Item,
    (agent, agent_color): (&str, Color),
    (text, color): (&str, Color),
    roster: &[(String, String)],
    width: usize,
) -> Vec<Row> {
    let style = Style::default().fg(color);
    let indent = note_indent();
    let flat = text.trim_end().replace('\t', "    ");
    let lead = agent_lead(agent, (color, agent_color));

    let mut rows = if !flat.contains('\n') && lead_width(agent) + 1 + flat.width() <= width {
        markdown::plain(&flat, width, style, &[lead[0].clone(), lead[1].clone(), Span::raw(" ")])
    } else {
        let mut rows = vec![Row::plain(Line::from(lead.to_vec()))];

        rows.extend(markdown::plain(&flat, width, style, &indent));
        rows
    };

    if color == theme::pal().error() {
        for hint in error_hint(agent, text, roster, resume_of(thread, item)) {
            rows.extend(markdown::plain(&hint, width, theme::muted(), &indent));
        }
    }

    rows
}

/// `● agent` in BULLET and AGENT colors: a note's 1st row.
pub(super) fn agent_lead(agent: &str, (bullet, agent_color): (Color, Color)) -> [Span<'static>; 2] {
    [
        Span::styled("● ", Style::default().fg(bullet)),
        Span::styled(agent.to_string(), Style::default().fg(agent_color)),
    ]
}

fn lead_width(agent: &str) -> usize {
    2 + agent.width()
}

/// The blank before each row under `● agent`: the rows start at the agent's name.
pub(super) fn note_indent() -> [Span<'static>; 1] {
    [Span::raw("  ")]
}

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

/// The row of AGENT's edits note TEXT (C: the agent's color): 1 row of W columns, cut with ….
pub(super) fn edits_row(agent: &str, text: &str, color: Color, width: usize) -> Row {
    let muted = theme::pal().subtext0;
    let room = width.saturating_sub(2 + agent.width() + 1);
    let one = text.split_whitespace().collect::<Vec<_>>().join(" ");

    Row::plain(Line::from(vec![
        Span::styled("● ", Style::default().fg(muted)),
        Span::styled(format!("{agent} "), Style::default().fg(color)),
        Span::styled(crate::ui::thread_card::fit(&one, room), Style::default().fg(muted)),
    ]))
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
/// The auto resume time of note ITEM: the last usage-limit note of an agent the host resumes.
pub(super) fn resume_of(thread: &Thread, item: &Item) -> Option<u64> {
    let Item::Note { agent, .. } = item else { return None };
    let at = *thread.resumes.get(agent)?;
    let last =
        thread.items.iter().rev().find(
            |item| matches!(item, Item::Note { agent: owner, text, .. } if owner == agent && usage_limit(text)),
        )?;

    std::ptr::eq(last, item).then_some(at)
}
/// The network in an error text.
pub(crate) fn offline(msg: &str) -> bool {
    [
        "ENOTFOUND",
        "ECONNREFUSED",
        "ECONNRESET",
        "ETIMEDOUT",
        "EAI_AGAIN",
        "Can't reach",
        "Connection error",
        "fetch failed",
    ]
    .iter()
    .any(|sign| msg.contains(sign))
}
/// The usage key (`claude@work`) of a roster entry ON (`claude@work/opus`).
fn usage_key(on: &str) -> &str {
    on.split('/').next().unwrap_or(on)
}
/// Agents (name, harness/model) other than SKIP not on usage key KEY: other harnesses and accounts.
pub(super) fn agents_off<'a>(roster: &'a [(String, String)], key: &str, skip: &str) -> Vec<&'a (String, String)> {
    roster
        .iter()
        .filter(|(name, on)| name != skip && usage_key(on) != key)
        .collect()
}
/// The hint rows of an error: what to do next, which agents can go on.
pub(super) fn error_hint(agent: &str, text: &str, roster: &[(String, String)], resume: Option<u64>) -> Vec<String> {
    let harness = roster
        .iter()
        .find(|(name, _)| name == agent)
        .map_or_default(|(_, on)| usage_key(on).to_owned());

    if usage_limit(text) {
        let alt = agents_off(roster, &harness, agent);
        let mut hints = vec![format!(
            "{agent} stopped: {} usage limit reached.",
            crate::engine::accounts::label(&harness)
        )];

        if let Some(at) = resume {
            push_resume_hint(&mut hints, at);
        }

        if alt.is_empty() {
            hints.push("Agents on other harnesses or accounts: none".into());
        } else {
            hints.push(format!(
                "Agents on other harnesses or accounts: {}",
                alt.iter()
                    .map(|(name, on)| format!("@{name} ({})", usage_key(on)))
                    .collect::<Vec<_>>()
                    .join(", ")
            ));
            hints.push("Use @agent → ⇄ replace to continue.".into());
        }

        return hints;
    }

    if text.contains("plan mode") || text.contains("ExitPlanMode") {
        return vec![format!(
            "Fix: settings › agents → {agent} → mode → autopilot, then send the message again."
        )];
    }

    vec![if offline(text) {
        "Once the connection is back, send a message to continue.".into()
    } else {
        "Send a message to continue.".into()
    }]
}

fn push_resume_hint(hints: &mut Vec<String>, at: u64) {
    let now = crate::engine::now_ms();
    let left = if at > now { countdown(at - now) } else { "now".into() };

    hints.push(format!(
        "Resumes automatically in {left} ({}), codehead open or not · a message from you: resume off.",
        clock(at)
    ));
}
/// ` · 2 thoughts` for a run's stats (0 while thoughts are hidden).
pub(super) fn thought_count(thoughts: &[(usize, String)], fold: &Fold) -> String {
    match thoughts.len() {
        _ if fold.thoughts == Thoughts::Hidden => String::new(),
        0 => String::new(),
        1 => " · 1 thought".into(),
        count => format!(" · {count} thoughts"),
    }
}
