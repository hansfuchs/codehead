//! The inspector right of the canvas: the card under the cursor, its fields per kind, then its
//! errors and lint.

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::Style;
use ratatui::text::{Line, Span};
use ratatui::widgets::{Paragraph, Wrap};

use crate::engine::sequences::{self, Kind, Resolved};
use crate::features::sequences::canvas::kind_look;
use crate::ui::theme;

/// NODE of NODES in AREA: `◇ if / else · checks ok`, the fields of its kind, its prompt.
pub(super) fn draw_node_details(frame: &mut Frame, area: Rect, node: &Resolved, nodes: &[Resolved]) {
    let (glyph, kind, hue) = kind_look(node.kind);

    let mut lines = vec![
        Line::from(vec![
            Span::styled(format!("{glyph} {kind}"), Style::default().fg(hue)),
            Span::styled(" · ", theme::muted()),
            Span::styled(node.title.clone(), theme::bold()),
        ]),
        Line::raw(""),
    ];

    let fields = match node.kind {
        Kind::Agent => agent_fields(node),
        Kind::Check => check_fields(node),
        Kind::If => if_fields(node, nodes),
        Kind::Gate => gate_fields(node, nodes),
        Kind::Action => action_fields(node),
    };

    lines.extend(hang(fields, usize::from(area.width)));

    let at = nodes.iter().position(|other| other.id == node.id);
    let lint = sequences::lint(nodes);
    let problems = node
        .errors
        .iter()
        .map(|error| Line::styled(format!("! {error}"), Style::default().fg(theme::pal().error())))
        .chain(
            lint.iter()
                .filter(|(i, _)| Some(*i) == at)
                .map(|(_, text)| Line::styled(format!("⚠ {text}"), Style::default().fg(theme::pal().caution()))),
        );

    lines.push(Line::raw(""));
    lines.extend(problems);

    if node.kind == Kind::Agent && !node.text.trim().is_empty() {
        lines.push(Line::raw(""));
        lines.extend(
            node.text
                .lines()
                .map(|line| Line::styled(line.to_string(), theme::text())),
        );
    }

    frame.render_widget(Paragraph::new(lines).wrap(Wrap { trim: false }), area);
}

/// The key column of a field row.
const KEY_W: usize = 10;

fn field(key: &str, value: impl Into<String>) -> Line<'static> {
    Line::from(vec![
        Span::styled(format!("{key:<KEY_W$}"), theme::muted()),
        Span::styled(value.into(), theme::text()),
    ])
}

fn agent_fields(node: &Resolved) -> Vec<Line<'static>> {
    let agent = if node.agent.is_empty() {
        "the sequence's".to_string()
    } else {
        format!("@{} · a guest, the sequence stays yours", node.agent)
    };

    let mut lines = vec![
        field("step", node.step.clone().unwrap_or_else(|| "one-off text".into())),
        field("agent", agent),
        field(
            "output",
            if node.verdict {
                "verdict: pass / fail + findings"
            } else {
                "free"
            },
        ),
        field("done when", node.done.clone()),
    ];

    if !node.check.is_empty() {
        lines.push(field("check", node.check.clone()));
    }

    if node.gate {
        lines.push(field("gate", "you approve before the next step"));
    }

    if !node.needs.is_empty() {
        lines.push(field("needs", node.needs.join(", ")));
    }

    lines
}

fn check_fields(node: &Resolved) -> Vec<Line<'static>> {
    vec![
        field("run", node.check.clone()),
        field("passes", "exit 0: codehead decides, not the agent"),
        field("fails", "back to the step above, max 3, then your call"),
        field("tokens", "0"),
    ]
}

/// A step of NODES by index, as a card names it: `◆ implement`.
fn named(nodes: &[Resolved], at: usize) -> String {
    nodes.get(at).map_or_else(
        || "?".into(),
        |node| format!("{} {}", kind_look(node.kind).0, node.title),
    )
}

fn if_fields(node: &Resolved, nodes: &[Resolved]) -> Vec<Line<'static>> {
    let Some(branch) = &node.branch else {
        return Vec::new();
    };

    let mut lines = vec![Line::styled("when all of", theme::muted())];

    lines.extend(branch.when.iter().map(|(at, fact)| {
        Line::from(vec![
            Span::styled(format!("  {}", named(nodes, *at)), theme::text()),
            Span::styled(format!(" = {fact}"), theme::muted()),
        ])
    }));

    lines.push(Line::raw(""));

    let at = nodes.iter().position(|other| other.id == node.id).unwrap_or_default();

    lines.push(field(
        "yes",
        format!("→ {}", named(nodes, branch.yes.unwrap_or(at + 1))),
    ));

    if let Some((to, max)) = branch.otherwise {
        lines.push(field("else", format!("→ {}", named(nodes, to))));
        lines.push(field("", format!("↺ max {max}, then your call")));
    }

    lines.push(field("tokens", "0: facts, never prose"));

    lines
}

fn gate_fields(node: &Resolved, nodes: &[Resolved]) -> Vec<Line<'static>> {
    let skip = if node.skip.is_empty() {
        "never: you decide on every run".to_string()
    } else {
        format!("{}: passes without you, logged", node.skip)
    };

    let mut lines = vec![field("ask", node.title.clone()), field("skip when", skip)];

    for (outcome, to) in &node.edges {
        lines.push(field(outcome, format!("→ {}", named(nodes, *to))));
    }

    lines
}

fn action_fields(node: &Resolved) -> Vec<Line<'static>> {
    let draft = if node.act == "draft-pr" { "a draft PR" } else { "a PR" };

    vec![
        field("do", format!("{} · the agent opens {draft}", node.act)),
        field("needs", "its own branch · commits ahead · the ship gate"),
        field("blocked", "your call: try again, open anyway, or skip"),
        field("after", "the PR's URL in the log"),
    ]
}

/// Field rows wrap under their value, never under the key: the keys stay a column.
fn hang(lines: Vec<Line<'static>>, width: usize) -> Vec<Line<'static>> {
    let room = width.saturating_sub(KEY_W).max(8);

    lines
        .into_iter()
        .flat_map(|line| {
            let [key, value] = line.spans.as_slice() else {
                return vec![line];
            };

            let rows = crate::ui::text_wrap::rows(&value.content, room);
            if rows.is_empty() {
                return vec![line];
            }

            let keys = std::iter::once(key.clone()).chain(std::iter::repeat(Span::raw(" ".repeat(KEY_W))));

            keys.zip(rows)
                .map(|(key, row)| Line::from(vec![key, Span::styled(row, value.style)]))
                .collect()
        })
        .collect()
}
