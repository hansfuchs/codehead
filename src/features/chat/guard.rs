//! A guard note at the end of an agent's turn (`Kind::Guard`): the refs of other work it moved,
//! each with its put-back command behind a copy button, and what came or changed that runs as
//! the owner later. `● agent` has its own row: the rows under it start at the agent's name.

use super::{
    Color, Line, Row, Span, Style, UnicodeWidthStr, markdown,
    metadata::{agent_lead, note_indent},
    theme,
};
use crate::engine::store::{MovedRef, later_headline, refs_headline};

const COPY: &str = " copy ";

/// The rows of AGENT's guard note (REFS, LATER) in WIDTH, the agent's name in its color.
pub(super) fn guard_rows(
    (agent, agent_color): (&str, Color),
    refs: &[MovedRef],
    later: &[String],
    width: usize,
) -> Vec<Row> {
    let attention = theme::fg(theme::pal().attention());
    let indent = note_indent();
    let lead = agent_lead(agent, (theme::pal().attention(), agent_color));
    let mut rows = vec![Row::plain(Line::from(lead.to_vec()))];

    if !refs.is_empty() {
        let head = format!("{} (not yours? put back with copy):", refs_headline(refs));

        rows.extend(markdown::plain(&head, width, attention, &indent));

        for moved in refs {
            rows.extend(markdown::plain(&ref_line(moved), width, theme::muted(), &indent));
            rows.extend(undo_rows(moved, width, &indent));
        }
    }

    if !later.is_empty() {
        let head = format!("{} (read before the next `claude` there):", later_headline(later));

        rows.extend(markdown::plain(&head, width, attention, &indent));

        for name in later {
            rows.extend(markdown::plain(name, width, theme::muted(), &indent));
        }
    }

    rows
}

/// The searched text of a guard note.
pub(super) fn guard_text(refs: &[MovedRef], later: &[String]) -> String {
    refs.iter()
        .map(|moved| format!("{}\n{}", ref_line(moved), moved.undo()))
        .chain(later.iter().cloned())
        .collect::<Vec<_>>()
        .join("\n")
}

/// `fix/x  0e11649 → 15d5d2a · thread "…"`.
fn ref_line(moved: &MovedRef) -> String {
    let name = moved.name.strip_prefix("refs/heads/").unwrap_or(&moved.name);

    let before = if moved.before.is_empty() {
        "new"
    } else {
        short(&moved.before)
    };

    let after = moved.after.as_deref().map_or("gone", short);

    format!("{name}  {before} → {after} · {}", moved.whose)
}

fn short(object: &str) -> &str {
    object.get(..7).unwrap_or(object)
}

/// ` copy ` and the put-back command of MOVED, after INDENT; the button copies the command.
fn undo_rows(moved: &MovedRef, width: usize, indent: &[Span<'static>]) -> Vec<Row> {
    let command = moved.undo();
    let at = indent.iter().map(|span| span.content.width()).sum::<usize>() as u16;
    let mut first = indent.to_vec();
    let mut rest = indent.to_vec();

    first.extend([Span::styled(COPY, theme::accent()), Span::raw(" ")]);
    rest.push(Span::raw(crate::ui::padding::spaces(COPY.width() + 1)));
    let mut rows = markdown::plain_hanging(
        &command,
        width,
        Style::default().fg(theme::pal().subtext0),
        &first,
        &rest,
    );

    if let Some(row) = rows.first_mut() {
        row.copies.push((at, at + COPY.width() as u16, command));
    }

    rows
}
