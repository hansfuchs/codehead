use super::{Duration, Line, Style, View, chat, theme};
impl View {
    pub(super) fn pending_rows(&self) -> Vec<Line<'static>> {
        let mut extra: Vec<Line<'static>> = Vec::new();
        let right = self.stream.look == chat::Look::Bubbles;

        for (_, at, err) in &self.prompt.pending {
            pending_message(&mut extra, right, *at, err.as_deref());
        }

        // `> ship` runs (minutes: the whole check): its state stays in view until it ends
        if let Some((started, check)) = &self.shipping {
            ship_row(&mut extra, right, *started, check);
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
fn pending_message(extra: &mut Vec<Line<'static>>, right: bool, at: std::time::Instant, err: Option<&str>) {
    let status = match err {
        Some(error) => Line::styled(
            format!("send failed: {error}  "),
            Style::default().fg(theme::pal().error()),
        ),
        None if at.elapsed() > Duration::from_secs(90) => {
            Line::styled("unconfirmed · check the host log before a retry  ", theme::muted())
        }
        None => Line::styled(format!("sending… {}s  ", at.elapsed().as_secs()), theme::muted()),
    };

    extra.push(if right { status.right_aligned() } else { status });
}

/// `> ship` runs: what, for how long.
fn ship_row(extra: &mut Vec<Line<'static>>, right: bool, started: std::time::Instant, check: &str) {
    let status = Line::styled(
        format!("ship: {check} runs · {}s  ", started.elapsed().as_secs()),
        theme::fg(theme::pal().progress()),
    );

    extra.push(Line::raw(""));
    extra.push(if right { status.right_aligned() } else { status });
}
