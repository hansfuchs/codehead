use crate::domain::notifications::Note;
use crate::ui::theme;
use ratatui::style::{Modifier, Style};
use ratatui::text::Span;
/// Header count of NOTES: `2 notifications  ctrl+n`, 1 color, 0 icon; empty: 0 notes. The kinds
/// show in the list (ctrl+n), not in the header.
pub(crate) fn badge(notes: &[Note]) -> Vec<Span<'static>> {
    if notes.is_empty() {
        return Vec::new();
    }

    let noun = if notes.len() == 1 {
        "notification"
    } else {
        "notifications"
    };

    vec![
        Span::styled(
            format!("{} {noun}", notes.len()),
            Style::default()
                .fg(theme::pal().attention())
                .add_modifier(Modifier::BOLD),
        ),
        Span::raw("  "),
        Span::styled(
            format!("{} ", crate::infra::config::notifications_key().label),
            theme::muted(),
        ),
    ]
}

pub(crate) fn width(spans: &[Span]) -> u16 {
    spans
        .iter()
        .map(|span| unicode_width::UnicodeWidthStr::width(span.content.as_ref()) as u16)
        .sum()
}

/// The tag of a thread's card for its NOTES: the note of the highest kind, `+N` for the others.
pub(crate) fn card_tag(notes: &[&Note]) -> Option<Span<'static>> {
    let top = notes.iter().min_by_key(|note| note.kind)?;
    let more = notes.len() - 1;

    let text = if more > 0 {
        format!("{} {} +{more}", top.kind.icon(), top.kind.label())
    } else {
        format!("{} {}", top.kind.icon(), top.kind.label())
    };

    Some(Span::styled(
        text,
        Style::default().fg(top.kind.color()).add_modifier(Modifier::BOLD),
    ))
}
