use super::{
    ARM, Line, MergeBtn, Modifier, OverviewRows, Ready, Row, Span, State, Stop, Style, UnicodeWidthStr, Verdict,
    busy_label, chip, secs, theme,
};
use ratatui::style::Color;

pub(super) fn append_actions(overview: &mut OverviewRows<'_>) {
    // actions: the readiness banner, update, merge
    let ready = overview.pr.ready();
    let (title, detail) = ready.text();

    let (icon, color) = readiness_style(ready);

    let edge = Style::default().fg(color);

    let busy = overview
        .tab
        .and_then(|tab| tab.input.busy.as_ref())
        .and_then(busy_label);
    let btn = MergeBtn::of(overview.pr);
    let buttons = action_buttons(overview, &btn, busy);

    append_action_heading(overview, edge, icon, title, color, buttons);
    let detail = action_detail(overview, ready, &btn, busy, detail);

    append_action_footer(overview, edge, detail);
}

fn append_action_footer(overview: &mut OverviewRows<'_>, edge: Style, mut detail: String) {
    let reviewers: Vec<String> = overview
        .pr
        .reviewers
        .iter()
        .map(|(reviewer, state)| {
            format!(
                "{reviewer} {}",
                if state == "APPROVED" {
                    "✓"
                } else if state == "CHANGES_REQUESTED" {
                    "✕"
                } else {
                    "·"
                }
            )
        })
        .chain(overview.pr.requested.iter().map(|requested| format!("{requested} ◷")))
        .collect();

    if !reviewers.is_empty() {
        detail = format!("{detail} · reviews: {}", reviewers.join(", "));
    }

    for row in crate::ui::text_wrap::rows(&format!("  {detail}"), overview.width.saturating_sub(4)) {
        let pad = overview.width.saturating_sub(row.width() + 4);

        overview.rows.push(Row::new(on_panel(vec![
            Span::styled("▌ ", edge),
            Span::styled(row, theme::muted()),
            Span::raw(" ".repeat(pad + 2)),
        ])));
    }
}

/// SPANS as a row of the box: the panel's bg under each span with 0 bg of its own (a button
/// keeps its color).
fn on_panel(spans: Vec<Span<'static>>) -> Line<'static> {
    let bg = theme::pal().surface0;

    Line::from(
        spans
            .into_iter()
            .map(|span| {
                let style = span.style;

                span.style(Style {
                    bg: style.bg.or(Some(bg)),
                    ..style
                })
            })
            .collect::<Vec<_>>(),
    )
}

fn readiness_style(ready: Ready) -> (&'static str, Color) {
    match ready {
        Ready::Mergeable => ("✓", theme::pal().success()),
        Ready::Merged => ("◆", theme::pal().merged()),
        Ready::Conflicts | Ready::ChecksFailed | Ready::ChangesRequested | Ready::Closed => ("✕", theme::pal().error()),
        Ready::ChecksRunning | Ready::Unknown | Ready::Queued => ("◷", theme::pal().progress()),
        _ => ("!", theme::pal().attention()),
    }
}

fn is_armed(overview: &OverviewRows<'_>, stop: Stop) -> bool {
    overview
        .tab
        .and_then(|tab| tab.input.armed)
        .is_some_and(|(armed, at)| armed == stop && at.elapsed() < ARM)
}

fn action_buttons(overview: &OverviewRows<'_>, btn: &MergeBtn, busy: Option<&str>) -> Vec<(String, Stop, Style)> {
    let mut buttons = vec![status_button(overview)];

    if overview.pr.needs_update() {
        let label = if is_armed(overview, Stop::Update) {
            " enter again: update "
        } else if overview.pr.conflicts() {
            " resolve conflicts "
        } else {
            " update branch "
        };

        buttons.push((
            label.into(),
            Stop::Update,
            chip(
                theme::pal().info(),
                overview.focus == Some(Stop::Update) || is_armed(overview, Stop::Update),
            ),
        ));
    }

    if matches!(overview.pr.state, State::Open | State::Draft) {
        let (label, color) = btn.label(overview.pr);

        let (label, style) = match busy {
            Some(busy) => (busy.to_string(), chip(theme::pal().progress(), true)),
            None if is_armed(overview, Stop::Merge) => (format!(" enter again:{label}"), chip(color, true)),
            None => (label, chip(color, overview.focus == Some(Stop::Merge))),
        };

        buttons.push((label, Stop::Merge, style));
    }

    buttons
}

/// The status of the PR, a dropdown: the 1st button of the box.
fn status_button(overview: &OverviewRows<'_>) -> (String, Stop, Style) {
    let (color, label) = match overview.pr.state {
        State::Open => (theme::pal().success(), "● open"),
        State::Draft => (theme::pal().subtext0, "◌ draft"),
        State::Merged => (theme::pal().merged(), "◆ merged"),
        State::Closed => (theme::pal().error(), "✕ closed"),
    };

    (
        format!(" {label} ▾ "),
        Stop::Status,
        chip(color, overview.focus == Some(Stop::Status)),
    )
}

/// A row of the box (a solid panel, its left edge in the state's color): LEFT from its left
/// edge, BUTTONS up to its right edge.
fn boxed(width: usize, edge: Style, left: Vec<Span<'static>>, buttons: Vec<(String, Stop, Style)>) -> Row {
    let room = width.saturating_sub(4);
    let left_width: usize = left.iter().map(Span::width).sum();
    let buttons_width = buttons_columns(&buttons);
    let pad = room.saturating_sub(left_width + buttons_width);
    let mut spans = vec![Span::styled("▌ ", edge)];
    let mut stops = Vec::new();
    let mut x = 2 + left_width + pad;

    spans.extend(left);
    spans.push(Span::raw(" ".repeat(pad)));

    for (i, (label, stop, style)) in buttons.into_iter().enumerate() {
        if i > 0 {
            spans.push(Span::raw(" "));
            x += 1;
        }

        let label_width = label.width();

        stops.push((x as u16, label_width as u16, stop));
        spans.push(Span::styled(label, style));
        x += label_width;
    }

    spans.push(Span::raw("  "));

    Row {
        line: on_panel(spans),
        stops,
        input: 0,
        targets: Vec::new(),
    }
}

fn buttons_columns(buttons: &[(String, Stop, Style)]) -> usize {
    buttons
        .iter()
        .map(|button| button.0.width() + 1)
        .sum::<usize>()
        .saturating_sub(1)
}

/// BUTTONS in rows of max. ROOM columns, in order (a button wider than ROOM: cut).
fn button_rows(buttons: Vec<(String, Stop, Style)>, room: usize) -> Vec<Vec<(String, Stop, Style)>> {
    let mut rows: Vec<Vec<(String, Stop, Style)>> = vec![Vec::new()];

    for (label, stop, style) in buttons {
        let label = crate::ui::thread_card::fit(&label, room);
        let last = rows.last_mut().expect("1 row");

        if !last.is_empty() && buttons_columns(last) + 1 + label.width() > room {
            rows.push(vec![(label, stop, style)]);
        } else {
            last.push((label, stop, style));
        }
    }

    rows
}

fn append_action_heading(
    overview: &mut OverviewRows<'_>,
    edge: Style,
    icon: &str,
    title: &str,
    color: Color,
    buttons: Vec<(String, Stop, Style)>,
) {
    let room = overview.width.saturating_sub(4);
    let bold = Style::default().add_modifier(Modifier::BOLD);
    let head = format!("{icon} {title}");

    // auto-merge on: next to the state, in the merge color
    let auto = overview
        .pr
        .auto_merge
        .as_ref()
        .filter(|_| overview.pr.queued.is_none())
        .map_or_default(|method| format!(" · auto-merge on ({})", method.to_lowercase()));
    let mut rows = button_rows(buttons, room).into_iter();
    let first = rows.next().unwrap_or_default();

    // the state and the buttons on 1 row when they fit, else the state on rows of its own
    if head.width() + auto.width() + 2 + buttons_columns(&first) <= room {
        let left = vec![
            Span::styled(head, bold.fg(color)),
            Span::styled(auto, bold.fg(theme::pal().success())),
        ];

        overview.rows.push(boxed(overview.width, edge, left, first));
    } else {
        for row in crate::ui::text_wrap::rows(&format!("{head}{auto}"), room) {
            let left = vec![Span::styled(row, bold.fg(color))];

            overview.rows.push(boxed(overview.width, edge, left, Vec::new()));
        }

        overview.rows.push(boxed(overview.width, edge, Vec::new(), first));
    }

    for row in rows {
        overview.rows.push(boxed(overview.width, edge, Vec::new(), row));
    }
}

fn action_detail(
    overview: &OverviewRows<'_>,
    ready: Ready,
    btn: &MergeBtn,
    busy: Option<&str>,
    detail: &str,
) -> String {
    let mut detail = detail.to_string();

    if let Some(queue) = &overview.pr.queued {
        let mut parts = Vec::new();

        if queue.position > 0 {
            parts.push(format!("position {}", queue.position));
        }

        if !queue.state.is_empty() {
            parts.push(queue.state.to_lowercase().replace('_', " "));
        }

        if queue.eta > 0 {
            parts.push(format!("merges in ~{}", secs(queue.eta)));
        }

        if !parts.is_empty() {
            detail = parts.join(" · ");
        }
    }

    if is_armed(overview, Stop::Merge) {
        detail = format!("enter again: {}", btn.verb(overview.pr));
    } else if busy.is_some() {
        detail = format!("gh: {}…", btn.verb(overview.pr));
    } else if let MergeBtn::Off(why) = btn
        && overview.pr.state == State::Open
    {
        detail = format!("{detail} · {why}");
    }

    // ready, but checks failed that are not required: say so (0 "all requirements are met" alone)
    let failed = overview
        .pr
        .checks
        .iter()
        .filter(|check| check.verdict == Verdict::Fail)
        .count();

    if ready == Ready::Mergeable && failed > 0 {
        detail = format!(
            "{detail} · {failed} check{} failed (not required)",
            if failed == 1 { "" } else { "s" }
        );
    }

    detail
}
