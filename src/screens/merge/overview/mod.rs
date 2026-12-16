use std::fmt::Write as FormatWrite;

use super::targets::{DESCRIPTION, HIDDEN, THREAD, Target};
use super::{
    ARM, Edit, Kind, Line, Merge, MergeBtn, Modifier, Pr, Ready, Row, Span, State, Stop, Style, Sub, Tab, TextArea,
    UnicodeWidthStr, Verdict, busy_label, check_name, chip, gh, hex, secs, theme,
};

struct OverviewRows<'context> {
    pr: &'context Pr,
    width: usize,
    focus: Option<Stop>,
    edit: Option<&'context (Edit, TextArea)>,
    tab: Option<&'context Tab>,
    /// 2 panes: the description under the views row, the comments in rows of their own.
    wide: bool,
    rows: Vec<Row>,
}

impl Merge {
    /// The overview's rows of P in W columns; a wide view: the rows of its right pane (the
    /// comments) 2nd, else 0 rows there.
    pub(super) fn rows(&self, pr: &Pr, width: usize, focused: bool) -> (Vec<Row>, Vec<Row>) {
        let tab = self.tab_ref();
        let focus = if focused { tab.and_then(|tab| tab.focus) } else { None };
        let edit = tab.and_then(|tab| tab.input.edit.as_ref());
        let mut overview = OverviewRows {
            pr,
            width,
            focus,
            edit,
            tab,
            wide: self.wide(),
            rows: Vec::new(),
        };

        append_title(&mut overview);
        append_status(&mut overview);
        append_branches(&mut overview);
        append_labels(&mut overview);
        actions::append_actions(&mut overview);
        checks::append_checks(&mut overview);
        conversation::append_view(&mut overview);

        let left = std::mem::take(&mut overview.rows);

        if overview.wide {
            conversation::append_comments_pane(&mut overview);
        }

        (left, overview.rows)
    }
}

fn highlight(focus: Option<Stop>, stop: Stop, style: Style) -> Style {
    if focus == Some(stop) {
        style
            .bg(theme::pal().accent)
            .fg(theme::pal().on_accent)
            .add_modifier(Modifier::BOLD)
    } else {
        style
    }
}

fn input_rows(width: usize, input: &TextArea, single: bool) -> u16 {
    if single {
        3
    } else {
        (input.rows_for(width.saturating_sub(2) as u16) as u16).clamp(3, 14) + 2
    }
}

mod checks;
mod conversation;
mod place;
mod text;

/// The overview's columns at most: the comment panels' width, so every part ends on 1 edge.
pub(super) const MAX_WIDTH: usize = conversation::TEXT_CAP + conversation::PANEL_PAD;

/// TITLE split after its `feat(infra): ` prefix. 0 prefix: none, or one that takes over 1/2 of
/// WIDTH.
fn split_prefix(title: &str, width: usize) -> (&str, &str) {
    let Some(at) = title.find(": ") else {
        return ("", title);
    };

    let (prefix, rest) = title.split_at(at + 2);

    if at == 0 || prefix.trim_end().contains(char::is_whitespace) || prefix.width() > width / 2 {
        ("", title)
    } else {
        (prefix, rest)
    }
}

fn append_title(overview: &mut OverviewRows<'_>) {
    // hero: the title
    if let Some((Edit::Title, textarea)) = overview.edit {
        overview.rows.push(Row {
            line: Line::raw(""),
            stops: Vec::new(),
            input: input_rows(overview.width, textarea, true),
            targets: Vec::new(),
        });
        return;
    }

    let title = format!("{} #{}", overview.pr.title, overview.pr.pr.number);
    let style = highlight(
        overview.focus,
        Stop::Title,
        Style::default()
            .fg(theme::pal().text)
            .add_modifier(Modifier::BOLD | Modifier::UNDERLINED),
    );

    // a long title wraps as a list item: its rows start under the text after the prefix
    let (prefix, rest) = split_prefix(&title, overview.width);
    let hang = prefix.width();
    let mut rows = crate::ui::text_wrap::rows(rest, overview.width.saturating_sub(hang)).into_iter();
    let first = format!("{prefix}{}", rows.next().unwrap_or_default());

    // the 1st row takes the focus stop; the rest wraps below it
    overview
        .rows
        .push(Row::stop(Line::from(Span::styled(first, style)), Stop::Title));
    overview
        .rows
        .extend(rows.map(|row| Row::new(Line::from(vec![Span::raw(" ".repeat(hang)), Span::styled(row, style)]))));
}

fn append_status(overview: &mut OverviewRows<'_>) {
    // the repo, the author, the times (the status itself: a dropdown in the actions box)
    let mut meta = format!(
        "{} · {} · opened {}",
        overview.pr.pr.repo,
        overview.pr.author,
        gh::stamp(overview.pr.created)
    );

    if let Some(merged) = overview.pr.merged {
        write!(meta, " · merged {}", gh::stamp(merged)).unwrap();
    } else if let (Some(closed), State::Closed) = (overview.pr.closed, overview.pr.state) {
        write!(meta, " · closed {}", gh::stamp(closed)).unwrap();
    }

    overview.rows.extend(
        crate::ui::text_wrap::rows(&meta, overview.width)
            .into_iter()
            .map(|row| Row::new(Line::styled(row, theme::muted()))),
    );
}

fn append_branches(overview: &mut OverviewRows<'_>) {
    // the branches: on 1 row when they fit, else the head on rows of its own
    let branch = theme::fg(theme::pal().info());
    let (base, head) = (&overview.pr.base, &overview.pr.head);

    if base.width() + 3 + head.width() <= overview.width {
        overview.rows.push(Row::new(Line::from(vec![
            Span::styled(base.clone(), branch),
            Span::styled(" ← ", theme::muted()),
            Span::styled(head.clone(), branch),
        ])));
    } else {
        overview
            .rows
            .extend(stacked_branches(base, head, overview.width, branch));
    }

    // 0 id: GitHub was not read, its counts are 0 facts
    if overview.pr.id.is_empty() {
        overview.rows.push(Row::new(Line::styled("not read", theme::muted())));
        return;
    }

    // the size, on its own row
    overview.rows.push(Row::new(Line::from(vec![
        Span::styled(
            format!("+{}", overview.pr.additions),
            Style::default().fg(theme::pal().success()),
        ),
        Span::raw(" "),
        Span::styled(
            format!("−{}", overview.pr.deletions),
            Style::default().fg(theme::pal().error()),
        ),
        Span::styled(
            format!(
                " · {} · {}",
                crate::domain::naming::counted(overview.pr.files as usize, "file"),
                crate::domain::naming::counted(overview.pr.commits.len(), "commit")
            ),
            theme::muted(),
        ),
    ])));
}

/// BASE over `← HEAD`, each wrapped in WIDTH columns (the 2 names do not fit 1 row).
fn stacked_branches(base: &str, head: &str, width: usize, branch: Style) -> Vec<Row> {
    let wrap = |text: &str| crate::ui::text_wrap::rows(text, width.saturating_sub(2));
    let base_rows = wrap(base).into_iter().map(|row| Line::styled(row, branch));

    let head_rows = wrap(head).into_iter().enumerate().map(|(i, row)| {
        let lead = if i == 0 { "← " } else { "  " };

        Line::from(vec![Span::styled(lead, theme::muted()), Span::styled(row, branch)])
    });

    base_rows.chain(head_rows).map(Row::new).collect()
}

/// The chips of a labels row so far: a chip that does not fit starts the next row.
#[derive(Default)]
struct ChipRows {
    rows: Vec<Row>,
    spans: Vec<Span<'static>>,
    stops: Vec<(u16, u16, Stop)>,
    x: usize,
}

impl ChipRows {
    fn push(&mut self, text: &str, style: Style, stop: Option<Stop>, room: usize) {
        let text = crate::ui::thread_card::fit(text, room);
        let width = text.width();

        if self.x > 0 && self.x + width > room {
            self.wrap();
        }

        if let Some(stop) = stop {
            self.stops.push((self.x as u16, width as u16, stop));
        }

        self.spans.push(Span::styled(text, style));
        self.spans.push(Span::raw(" "));
        self.x += width + 1;
    }

    fn wrap(&mut self) {
        self.rows.push(Row {
            line: Line::from(std::mem::take(&mut self.spans)),
            stops: std::mem::take(&mut self.stops),
            input: 0,
            targets: Vec::new(),
        });
        self.x = 0;
    }
}

fn append_labels(overview: &mut OverviewRows<'_>) {
    // the labels: × removes, + adds; an empty row sets them apart from the branches
    let mut chips = ChipRows::default();

    for (i, label) in overview.pr.labels.iter().enumerate() {
        let text = if overview.pr.can_edit {
            format!(" {} × ", label.name)
        } else {
            format!(" {} ", label.name)
        };

        chips.push(
            &text,
            chip(hex(&label.color), overview.focus == Some(Stop::Label(i))),
            Some(Stop::Label(i)),
            overview.width,
        );
    }

    if overview.pr.can_edit {
        chips.push(
            " + label ",
            chip(theme::pal().accent, overview.focus == Some(Stop::AddLabel)),
            Some(Stop::AddLabel),
            overview.width,
        );
    } else if overview.pr.labels.is_empty() {
        chips.push("0 labels", theme::muted(), None, overview.width);
    }

    chips.wrap();
    overview.rows.push(Row::new(Line::raw("")));
    overview.rows.append(&mut chips.rows);
    overview.rows.push(Row::new(Line::raw("")));
}

mod actions;

#[cfg(test)]
#[path = "merge_overview_tests.rs"]
mod tests;
