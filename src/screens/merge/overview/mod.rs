use std::fmt::Write as FormatWrite;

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
    rows: Vec<Row>,
}

impl Merge {
    /// The overview's rows of P in W columns.
    pub(super) fn rows(&self, pr: &Pr, width: usize, focused: bool) -> Vec<Row> {
        let tab = self.tab_ref();
        let focus = if focused { tab.and_then(|tab| tab.focus) } else { None };
        let edit = tab.and_then(|tab| tab.input.edit.as_ref());
        let mut overview = OverviewRows {
            pr,
            width,
            focus,
            edit,
            tab,
            rows: Vec::new(),
        };

        append_title(&mut overview);
        append_status(&mut overview);
        append_branches(&mut overview);
        append_labels(&mut overview);
        actions::append_actions(&mut overview);
        checks::append_checks(&mut overview);
        conversation::append_view(&mut overview);

        overview.rows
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

fn append_title(overview: &mut OverviewRows<'_>) {
    // hero: the title
    if let Some((Edit::Title, textarea)) = overview.edit {
        overview.rows.push(Row {
            line: Line::raw(""),
            stops: Vec::new(),
            input: input_rows(overview.width, textarea, true),
        });
    } else {
        let title = format!("{} #{}", overview.pr.title, overview.pr.pr.number);
        let style = highlight(
            overview.focus,
            Stop::Title,
            Style::default()
                .fg(theme::pal().text)
                .add_modifier(Modifier::BOLD | Modifier::UNDERLINED),
        );

        // the 1st row takes the focus stop; the rest of a long title wraps below it
        let mut rows = crate::ui::text_wrap::rows(&title, overview.width).into_iter();
        let first = rows.next().unwrap_or_default();

        overview
            .rows
            .push(Row::stop(Line::from(Span::styled(first, style)), Stop::Title));
        overview
            .rows
            .extend(rows.map(|row| Row::new(Line::from(Span::styled(row, style)))));
    }
}

fn append_status(overview: &mut OverviewRows<'_>) {
    // the status (a dropdown), the author, the times
    let (color, label) = match overview.pr.state {
        State::Open => (theme::pal().success(), "● open"),
        State::Draft => (theme::pal().subtext0, "◌ draft"),
        State::Merged => (theme::pal().merged(), "◆ merged"),
        State::Closed => (theme::pal().error(), "✕ closed"),
    };

    let status = format!(" {label} ▾ ");
    let status_width = status.width() as u16;
    let style = chip(color, overview.focus == Some(Stop::Status));
    let mut meta = format!("  {} · opened {}", overview.pr.author, gh::stamp(overview.pr.created));

    if let Some(merged) = overview.pr.merged {
        write!(meta, " · merged {}", gh::stamp(merged)).unwrap();
    } else if let (Some(closed), State::Closed) = (overview.pr.closed, overview.pr.state) {
        write!(meta, " · closed {}", gh::stamp(closed)).unwrap();
    }

    overview.rows.push(Row {
        line: Line::from(vec![Span::styled(status, style), Span::styled(meta, theme::muted())]),
        stops: vec![(0, status_width, Stop::Status)],
        input: 0,
    });
}

fn append_branches(overview: &mut OverviewRows<'_>) {
    // the branches, the size
    overview.rows.push(Row::new(Line::from(vec![
        Span::styled(overview.pr.base.clone(), theme::fg(theme::pal().info())),
        Span::styled(" ← ", theme::muted()),
        Span::styled(overview.pr.head.clone(), theme::fg(theme::pal().info())),
        Span::styled("  ", theme::muted()),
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
            format!(" · {} files · {} commits", overview.pr.files, overview.pr.commits.len()),
            theme::muted(),
        ),
    ])));
}

fn append_labels(overview: &mut OverviewRows<'_>) {
    // the labels: × removes, + adds
    let mut spans = Vec::new();
    let mut stops = Vec::new();
    let mut x = 0u16;

    for (i, label) in overview.pr.labels.iter().enumerate() {
        let text = if overview.pr.can_edit {
            format!(" {} × ", label.name)
        } else {
            format!(" {} ", label.name)
        };

        let width = text.width() as u16;

        spans.push(Span::styled(
            text,
            chip(hex(&label.color), overview.focus == Some(Stop::Label(i))),
        ));
        spans.push(Span::raw(" "));
        stops.push((x, width, Stop::Label(i)));
        x += width + 1;
    }

    if overview.pr.can_edit {
        spans.push(Span::styled(
            " + label ",
            chip(theme::pal().accent, overview.focus == Some(Stop::AddLabel)),
        ));
        stops.push((x, 9, Stop::AddLabel));
    } else if overview.pr.labels.is_empty() {
        spans.push(Span::styled("0 labels", theme::muted()));
    }

    overview.rows.push(Row {
        line: Line::from(spans),
        stops,
        input: 0,
    });
    overview.rows.push(Row::new(Line::raw("")));
}

mod actions;
