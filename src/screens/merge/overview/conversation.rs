use super::{
    Edit, Kind, Line, Modifier, OverviewRows, Row, Span, Stop, Style, Sub, UnicodeWidthStr, gh, highlight, input_rows,
    theme,
};

/// The text of a comment and of the description: max. this many columns (a line reads in 1 look).
pub(super) const TEXT_CAP: usize = 80;
/// The columns a comment's panel has around its text: the edge left, the same room right.
pub(super) const PANEL_PAD: usize = 4;

/// The views row (comments, description, changes), then the rows of the view picked.
pub(super) fn append_view(overview: &mut OverviewRows<'_>) {
    let sub = overview.tab.map_or_default(|tab| tab.sub);
    let (line, _) = super::super::view_tabs(sub, overview.pr.threads.len(), overview.focus == Some(Stop::Subs));
    let width = line.width() as u16;

    overview.rows.push(Row {
        line,
        stops: vec![(0, width, Stop::Subs)],
        input: 0,
    });
    overview.rows.push(Row::new(Line::raw("")));

    if sub == Sub::Description {
        append_description(overview);
    } else {
        append_comments(overview);
    }
}

fn append_comments(overview: &mut OverviewRows<'_>) {
    // latest first, replies in the panel of their thread
    append_new_comment(overview);
    overview.rows.push(Row::new(Line::raw("")));

    for (index, thread) in overview.pr.threads.iter().enumerate() {
        append_thread(overview, index, thread);
    }
}

fn comment_hint(comment: &gh::Comment) -> &'static str {
    if comment.mine {
        "  enter: edit / delete"
    } else if comment.kind == Kind::Line {
        "  enter: reply"
    } else {
        "  enter: quote in a reply"
    }
}

fn append_edit_input(overview: &mut OverviewRows<'_>) {
    if let Some((_, textarea)) = overview.edit {
        overview.rows.push(Row {
            line: Line::raw(""),
            stops: Vec::new(),
            input: input_rows(overview.width, textarea, false),
        });
    }
}

fn append_description(overview: &mut OverviewRows<'_>) {
    if let Some((Edit::Body, textarea)) = overview.edit {
        overview.rows.push(Row {
            line: Line::raw(""),
            stops: vec![(0, 0, Stop::Body)],
            input: input_rows(overview.width, textarea, false),
        });
        return;
    }

    if overview.pr.can_edit {
        overview.rows.push(Row::stop(
            Line::styled(
                "  edit the description",
                highlight(overview.focus, Stop::Body, theme::muted()),
            ),
            Stop::Body,
        ));

        // a row of the description too: its stop is 1 span of rows for the scroll
        overview.rows.push(Row::stop(Line::raw(""), Stop::Body));
    }

    if overview.pr.body.trim().is_empty() {
        overview
            .rows
            .push(Row::stop(Line::styled("  0 description", theme::muted()), Stop::Body));
        return;
    }

    let room = overview.width.saturating_sub(2).min(TEXT_CAP);

    for rendered in crate::ui::markdown::markdown(&overview.pr.body, room, &[Span::raw("  ")]) {
        overview.rows.push(Row::stop(rendered.line, Stop::Body));
    }
}

/// 1 thread's panel: the bg of a file's rows in the changes view, 1 width for every row.
struct Panel {
    index: usize,
    width: usize,
    /// The left edge: accent on the thread with the focus (as the open PR's row in the list).
    edge: Span<'static>,
    on_line: String,
    state: &'static str,
}

impl Panel {
    /// LINE on the panel's bg, filled to its width; a click on it: STOP.
    fn row(&self, line: Line<'static>, stop: Stop) -> Row {
        let bg = theme::pal().surface0;
        let fill = self.width.saturating_sub(line.width());

        let mut spans: Vec<Span<'static>> = line
            .spans
            .into_iter()
            .map(|span| {
                let style = Style {
                    bg: span.style.bg.or(Some(bg)),
                    ..span.style
                };

                Span::styled(span.content, style)
            })
            .collect();

        spans.push(Span::styled(" ".repeat(fill), Style::default().bg(bg)));

        Row::stop(Line::from(spans), stop)
    }
}

fn append_new_comment(overview: &mut OverviewRows<'_>) {
    match overview.edit {
        Some((Edit::Comment | Edit::RequestChanges, textarea)) => {
            overview.rows.push(Row::stop(
                Line::styled(
                    "  + write a comment",
                    highlight(overview.focus, Stop::NewComment, theme::accent()),
                ),
                Stop::NewComment,
            ));
            overview.rows.push(Row {
                line: Line::raw(""),
                stops: Vec::new(),
                input: input_rows(overview.width, textarea, false),
            });
        }
        _ => overview.rows.push(Row::stop(
            Line::styled(
                "  + write a comment",
                highlight(overview.focus, Stop::NewComment, theme::muted()),
            ),
            Stop::NewComment,
        )),
    }
}

fn panel(overview: &OverviewRows<'_>, index: usize, thread: &gh::Thread) -> Panel {
    let picked = matches!(overview.focus, Some(Stop::Comment(focused, _)) if focused == index);

    let on_line = thread
        .path
        .as_ref()
        .map_or_default(|path| format!(" · {path}:{}", thread.line.unwrap_or(0)));

    let state = if thread.resolved {
        " · resolved"
    } else if thread.outdated {
        " · outdated"
    } else {
        ""
    };

    Panel {
        index,
        width: overview.width.min(TEXT_CAP + PANEL_PAD),
        edge: if picked {
            Span::styled("▌ ", theme::accent())
        } else {
            Span::raw("  ")
        },
        on_line,
        state,
    }
}

fn append_thread(overview: &mut OverviewRows<'_>, index: usize, thread: &gh::Thread) {
    let panel = panel(overview, index, thread);

    for (position, comment) in std::iter::once(&thread.root).chain(&thread.replies).enumerate() {
        if position > 0 {
            let above = Stop::Comment(index, position - 1);

            overview.rows.push(panel.row(Line::from(panel.edge.clone()), above));
        }

        append_comment(overview, &panel, position, comment);
    }

    if let Some((Edit::Reply(reply_thread, _), textarea)) = overview.edit
        && *reply_thread == index
    {
        overview.rows.push(Row {
            line: Line::raw(""),
            stops: Vec::new(),
            input: input_rows(overview.width, textarea, false),
        });
    }

    overview.rows.push(Row::new(Line::raw("")));
}

/// Who wrote COMMENT, and the rest of its head: when (the full stamp), the verdict, the line.
fn comment_heading(comment: &gh::Comment, position: usize, panel: &Panel) -> (String, String) {
    let verdict = match comment.verdict.as_str() {
        "APPROVED" => " · approved",
        "CHANGES_REQUESTED" => " · requested changes",
        _ => "",
    };

    let who = if comment.mine {
        format!("{} (you)", comment.author)
    } else {
        comment.author.clone()
    };

    if position == 0 {
        let rest = format!(
            " · {}{verdict}{}{}",
            gh::stamp(comment.created),
            panel.on_line,
            panel.state
        );

        (who, rest)
    } else {
        (format!("↳ {who}"), format!(" · {}", gh::stamp(comment.created)))
    }
}

fn append_comment(overview: &mut OverviewRows<'_>, panel: &Panel, position: usize, comment: &gh::Comment) {
    let stop = Stop::Comment(panel.index, position);
    let indent = if position == 0 { "" } else { "  " };

    append_comment_head(overview, panel, position, comment);
    let editing = matches!(overview.edit, Some((Edit::Change(edit_thread, edit_position, ..), _)) if *edit_thread == panel.index && *edit_position == position);

    if editing {
        append_edit_input(overview);
        return;
    }

    let prefix = [panel.edge.clone(), Span::raw(indent)];
    let room = panel.width.saturating_sub(PANEL_PAD + indent.width());

    for rendered in crate::ui::markdown::markdown(&comment.body, room, &prefix) {
        overview.rows.push(panel.row(rendered.line, stop));
    }
}

fn append_comment_head(overview: &mut OverviewRows<'_>, panel: &Panel, position: usize, comment: &gh::Comment) {
    let stop = Stop::Comment(panel.index, position);
    let (who, rest) = comment_heading(comment, position, panel);

    let hint = if overview.focus == Some(stop) {
        comment_hint(comment)
    } else {
        ""
    };

    let name = Style::default()
        .fg(if comment.mine {
            theme::pal().info()
        } else {
            theme::pal().text
        })
        .add_modifier(Modifier::BOLD);
    let room = panel.width.saturating_sub(PANEL_PAD + who.width() + hint.width());

    let line = Line::from(vec![
        panel.edge.clone(),
        Span::styled(who, highlight(overview.focus, stop, name)),
        Span::styled(
            crate::ui::thread_card::fit(&rest, room),
            highlight(overview.focus, stop, theme::muted()),
        ),
        Span::styled(hint, theme::muted()),
    ]);

    overview.rows.push(panel.row(line, stop));
}
