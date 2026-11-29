use super::compact::{Group, groups};
use super::detail::spark_over;
use super::render::{next_cost, share_of};
use super::{AgentRow, AgentUse, Limit, Line, Show, Snap, Span, Style, agents, human, theme, until, window};

/// Width of the agents table's name column at least.
const NAME_MIN: usize = 6;
/// Columns of the agents table right of the name, its turns column incl.
const TABLE_WIDTH: usize = 47;
/// Columns of the label left of a plan window, the sparklines, the next message.
const LABEL_WIDTH: usize = 10;

/// The expanded box's details, WIDTH columns: the thread, its harnesses (agents, plan windows),
/// the next message. The compact rows go below them (`draw_at`).
pub(super) fn expanded_lines(snapshot: &Snap, show: Show, now: u64, width: usize) -> Vec<Line<'static>> {
    let mut lines = thread_lines(snapshot, now, width);

    for group in groups(snapshot) {
        lines.push(Line::raw(""));
        lines.extend(group_lines(&group, snapshot, show, now, width));
    }

    if !show.next.to.is_empty() {
        lines.push(Line::raw(""));
        lines.push(next_line(snapshot, show));
    }

    lines
}

/// The thread's totals: title + $, cache + turns, the last hour and 24h of tokens.
fn thread_lines(snapshot: &Snap, now: u64, width: usize) -> Vec<Line<'static>> {
    let sum = |field: fn(&AgentUse) -> u64| snapshot.agents.iter().map(|agent| field(&agent.usage)).sum::<u64>();
    let (input, output, cache_read, cache_write, turns) = (
        sum(|usage| usage.input),
        sum(|usage| usage.output),
        sum(|usage| usage.cache_read),
        sum(|usage| usage.cache_write),
        sum(|usage| usage.turns),
    );
    let total = format!("${:.2} · {} tok", snapshot.cost, human(input + output));
    let title = crate::ui::thread_card::fit(&snapshot.title, width.saturating_sub(total.chars().count() + 2));
    let gap = width.saturating_sub(title.chars().count() + total.chars().count());
    let hit = (cache_read * 100).checked_div(input + cache_read).unwrap_or(0);

    let per_turn = if turns > 0 {
        format!(" · {turns} turns · ${:.3} per turn", snapshot.cost / turns as f64)
    } else {
        String::new()
    };

    let samples: Vec<(u64, u64)> = snapshot
        .agents
        .iter()
        .flat_map(|agent| agent.usage.samples.iter().copied())
        .collect();
    let spark_width = width.saturating_sub(10);

    vec![
        Line::from(vec![
            Span::styled(title, theme::bold()),
            Span::raw(" ".repeat(gap)),
            Span::styled(total, theme::text()),
        ]),
        Line::styled(
            format!("in {} · out {}{per_turn}", human(input), human(output)),
            theme::muted(),
        ),
        Line::styled(
            format!(
                "cache {} read · {} write · hit {hit}%",
                count(cache_read),
                count(cache_write)
            ),
            theme::muted(),
        ),
        spark_line("last hour", &spark_over(&samples, spark_width, 3_600, now)),
        spark_line("last 24h", &spark_over(&samples, spark_width, 86_400, now)),
    ]
}

fn spark_line(label: &str, spark: &str) -> Line<'static> {
    Line::from(vec![
        Span::styled(format!("{label:<10}"), theme::muted()),
        Span::styled(spark.to_string(), theme::fg(theme::pal().info())),
    ])
}

/// 1 harness: its $ and tokens, a table of its agents, its plan windows in words.
fn group_lines(group: &Group, snapshot: &Snap, show: Show, now: u64, width: usize) -> Vec<Line<'static>> {
    let usd: f64 = group.agents.iter().map(|agent| agent.usage.usd).sum();
    let tokens: u64 = group
        .agents
        .iter()
        .map(|agent| agent.usage.input + agent.usage.output)
        .sum();
    let total = format!("${usd:.2} · {} tok", human(tokens));
    let gap = width.saturating_sub(group.harness.chars().count() + total.chars().count());
    let name_width = group
        .agents
        .iter()
        .map(|agent| agent.name.chars().count())
        .max()
        .unwrap_or(0)
        .max(NAME_MIN)
        + 1;

    // a narrow box (the sidebar's): 0 turns column, the $ column stays
    let turns = width >= name_width + TABLE_WIDTH;
    let mut lines = vec![
        Line::from(vec![
            Span::styled(group.harness.to_string(), theme::bold()),
            Span::raw(" ".repeat(gap)),
            Span::styled(total, theme::muted()),
        ]),
        Line::styled(
            format!(
                "{:name_width$}{}",
                "",
                table_row(["in", "out", "cache r", "cache w", "turns", "$"], turns)
            ),
            theme::muted(),
        ),
    ];

    for agent in &group.agents {
        lines.extend(agent_lines(agent, name_width, turns, width));
    }

    let cost_next = next_cost(snapshot, show.next);

    for limit in &group.limits {
        lines.extend(window_lines(limit, cost_next, now, width));
    }

    lines
}

/// An agent's row of the table (TURNS: with its turns column), and its sessions + context below
/// (as many rows as WIDTH asks).
fn agent_lines(agent: &AgentRow, name_width: usize, turns: bool, width: usize) -> Vec<Line<'static>> {
    let usage = &agent.usage;
    let mut style = Style::default().fg(agents::color(agent.color.as_deref()));

    if agent.live {
        style = style.add_modifier(ratatui::style::Modifier::BOLD);
    }

    let sessions = match usage.sessions {
        1 => "1 session".to_string(),
        count => format!("{count} sessions"),
    };

    let mut notes = vec![if agent.live { "live" } else { "ended" }.to_string(), sessions];

    if let Some((used, size)) = usage.ctx.filter(|(_, size)| *size > 0) {
        notes.push(format!(
            "context {} of {} ({}%)",
            human(used),
            human(size),
            used * 100 / size
        ));
    }

    let cache = crate::domain::cache::label(&usage.harness, usage.last_turn, crate::engine::now_ms());

    if !cache.is_empty() {
        notes.push(cache);
    }

    let cells = [
        human(usage.input),
        human(usage.output),
        human(usage.cache_read),
        human(usage.cache_write),
        usage.turns.to_string(),
        format!("${:.2}", usage.usd),
    ];
    let mut lines = vec![Line::from(vec![
        Span::styled(format!("{:name_width$}", agent.name), style),
        Span::styled(table_row(cells.each_ref().map(String::as_str), turns), theme::text()),
    ])];

    lines.extend(
        wrapped(&notes, width.saturating_sub(name_width))
            .into_iter()
            .map(|row| Line::styled(format!("{:name_width$}{row}", ""), theme::muted())),
    );

    lines
}

/// The cells of a table row right of the name: in, out, cache read, cache write, turns (TURNS:
/// shown), $.
fn table_row(cells: [&str; 6], turns: bool) -> String {
    let [input, output, cache_read, cache_write, count, usd] = cells;
    let count = if turns { format!("{count:>6}") } else { String::new() };

    format!("{input:>7}{output:>7}{cache_read:>9}{cache_write:>9}{count}{usd:>9}")
}

/// PARTS joined by ` · ` into rows of max. WIDTH columns (a part alone is never cut here).
fn wrapped(parts: &[String], width: usize) -> Vec<String> {
    let mut rows: Vec<String> = Vec::new();

    for part in parts {
        match rows.last_mut() {
            Some(row) if row.chars().count() + 3 + part.chars().count() <= width => {
                row.push_str(" · ");
                row.push_str(part);
            }
            _ => rows.push(part.clone()),
        }
    }

    rows
}

/// A plan window in words: used %, its reset, the next message's share, $ per 1 % (as many rows
/// as WIDTH asks).
fn window_lines(limit: &Limit, cost_next: Option<(u64, f64)>, now: u64, width: usize) -> Vec<Line<'static>> {
    let fresh = limit.resets.is_some_and(|at| at <= now);
    let pct = if fresh { 0.0 } else { limit.pct };
    let mut parts = vec![format!("{pct:.0}%")];

    match limit.resets {
        _ if fresh => parts.push("new window".to_string()),
        Some(at) => parts.push(format!("resets in {}", until(at, now))),
        None => {}
    }

    let share = share_of(limit, cost_next);

    if share > 0.0 {
        parts.push(format!("next +{share:.1}%"));
    }

    if let Some(rate) = limit.usd_per_pct {
        parts.push(format!("${rate:.2} per 1%"));
    }

    let label = window(&limit.label);

    wrapped(&parts, width.saturating_sub(LABEL_WIDTH))
        .into_iter()
        .enumerate()
        .map(|(i, row)| window_row(if i == 0 { &label } else { "" }, &row, i == 0))
        .collect()
}

/// 1 row of a plan window: its LABEL column, then ROW (FIRST: the used % in the text's color).
fn window_row(label: &str, row: &str, first: bool) -> Line<'static> {
    let (used, rest) = match row.split_once(" · ") {
        Some((used, rest)) if first => (used.to_string(), format!(" · {rest}")),
        _ if first => (row.to_string(), String::new()),
        _ => (String::new(), row.to_string()),
    };

    Line::from(vec![
        Span::styled(format!("{label:<LABEL_WIDTH$}"), theme::muted()),
        Span::styled(used, theme::text()),
        Span::styled(rest, theme::muted()),
    ])
}

/// The next message: its recipients, the least tokens and $ it costs.
fn next_line(snapshot: &Snap, show: Show) -> Line<'static> {
    let mut spans = vec![
        Span::styled(format!("{:<10}", "next"), theme::muted()),
        Span::styled(
            show.next
                .to
                .iter()
                .map(|name| format!("@{name}"))
                .collect::<Vec<_>>()
                .join(" "),
            theme::text(),
        ),
    ];

    match next_cost(snapshot, show.next) {
        Some((tok, usd)) => {
            spans.push(Span::styled(format!("  ≥{} tok", human(tok)), theme::text()));
            spans.push(Span::styled(format!(" ~${usd:.2}"), theme::muted()));
        }
        None => spans.push(Span::styled("  0 context yet", theme::muted())),
    }

    Line::from(spans)
}

/// VALUE as `human`, 0 as `0` (in a sentence a `·` reads as a separator).
fn count(value: u64) -> String {
    if value == 0 { "0".into() } else { human(value) }
}
