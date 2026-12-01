//! The text of a PR (the description, a comment) as rows: Markdown as GitHub shows it, its
//! folds, links and copy buttons as click targets.

use super::{Line, OverviewRows, Span, Target};

type Targets = Vec<(u16, u16, Target)>;

/// TEXT (comment ID's, `DESCRIPTION`: the description's) in ROOM columns after PREFIX.
pub(super) fn text_rows(
    overview: &OverviewRows<'_>,
    id: u64,
    text: &str,
    room: usize,
    prefix: &[Span<'static>],
) -> Vec<(Line<'static>, Targets)> {
    let toggled = overview.tab.map_or_default(|tab| tab.toggled(id));

    crate::ui::markdown::markdown_folded(text, room, prefix, &toggled)
        .into_iter()
        .map(|row| {
            // a link in a summary: the link, its fold everywhere else on the row
            let links = row
                .links
                .into_iter()
                .map(|(from, to, url)| (from, to, Target::Link(url)));
            let copies = row
                .copies
                .into_iter()
                .map(|(from, to, text)| (from, to, Target::Copy(text)));
            let fold = row
                .fold
                .map(|fold| (0, row.line.width() as u16, Target::Fold(id, fold)));

            (row.line, links.chain(copies).chain(fold).collect())
        })
        .collect()
}
