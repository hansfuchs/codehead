//! A review comment in the diff view: its 1st line on its head row when it fits there, the rest
//! wrapped on the rows below (a reply: the same, below its own head).

use super::{Comment, UnicodeWidthStr, View, stamp};

impl View {
    /// Columns of a note row (comment, finding, GitHub thread): the built width, 0 side borders.
    pub(super) fn note_width(&self) -> usize {
        usize::from(self.layout.built_w).saturating_sub(2)
    }

    /// The head row of COMMENT: `● major ` (picked mark, severity), then
    /// `✎ id lines · author · sent: `.
    pub(super) fn comment_head(&self, comment: &Comment) -> (String, String) {
        let pick = if self.scm.comment_picks.contains(&comment.id) {
            "● "
        } else {
            ""
        };

        let sent = if comment.sent { " · sent" } else { "" };

        (
            format!("{pick}{} ", comment.level.label()),
            format!("✎ {} {} · {}{sent}: ", comment.id, comment.at(), comment.author()),
        )
    }

    /// COMMENT's text: (its part on the head row, the rows below it, indented 2).
    pub(super) fn comment_text(&self, comment: &Comment) -> (String, Vec<String>) {
        let (sev, head) = self.comment_head(comment);
        let inner = self.note_width();

        text_rows(
            &comment.text,
            inner.saturating_sub(sev.width() + head.width()),
            inner.saturating_sub(2),
        )
    }

    /// Reply INDEX of COMMENT: (its part on its head row, the rows below it, indented 6).
    pub(super) fn reply_text(&self, comment: &Comment, index: usize) -> (String, Vec<String>) {
        let Some(reply) = comment.replies.get(index) else {
            return (String::new(), Vec::new());
        };

        let inner = self.note_width();

        text_rows(
            &reply.text,
            inner.saturating_sub(reply_head(reply).width()),
            inner.saturating_sub(6),
        )
    }
}

/// `  ↳ ● author · when: `: the head of REPLY (● while unseen).
pub(super) fn reply_head(reply: &crate::domain::changes::Reply) -> String {
    let dot = if reply.unseen { "● " } else { "" };

    format!("  ↳ {dot}{} · {}: ", reply.author(), stamp(reply.at))
}

/// TEXT's 1st line on a head row of `head_room` columns when it fits (else 0 text there), the rest
/// in rows of max. WIDTH.
fn text_rows(text: &str, head_room: usize, width: usize) -> (String, Vec<String>) {
    let mut lines = text.lines();
    let first = lines.next().unwrap_or_default();

    if first.width() <= head_room {
        let rest = lines.collect::<Vec<_>>().join("\n");

        return (first.to_string(), crate::ui::text_wrap::rows(&rest, width));
    }

    (String::new(), crate::ui::text_wrap::rows(text, width))
}
