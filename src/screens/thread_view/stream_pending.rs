use super::{Duration, Line, Style, View, chat, theme};
impl View {
    pub(super) fn pending_rows(&self) -> Vec<Line<'static>> {
        let mut extra: Vec<Line<'static>> = Vec::new();
        let right = self.stream.look == chat::Look::Bubbles;

        for sent in &self.prompt.pending {
            pending_message(&mut extra, right, sent);
        }

        if let Some((new, old, _)) = &self.prompt.queued {
            extra.push(Line::raw(""));
            extra.push(Line::styled(
                format!("  {new} replaces {old} after {old}'s turn · esc: interrupt {old}"),
                theme::fg(theme::pal().progress()),
            ));
        }

        extra
    }
}

/// A sent message's status below its bubble (the bubble: in the stream, `append_pending`).
fn pending_message(extra: &mut Vec<Line<'static>>, right: bool, sent: &super::pending::Pending) {
    let waited = Duration::from_millis(crate::engine::now_ms().saturating_sub(sent.sent));

    let status = match &sent.error {
        Some(error) => Line::styled(
            format!("send failed: {error}  "),
            Style::default().fg(theme::pal().error()),
        ),
        None if waited > Duration::from_secs(90) => {
            Line::styled("unconfirmed · check the host log before a retry  ", theme::muted())
        }
        None => Line::styled(format!("sending… {}s  ", waited.as_secs()), theme::muted()),
    };

    extra.push(if right { status.right_aligned() } else { status });
}
