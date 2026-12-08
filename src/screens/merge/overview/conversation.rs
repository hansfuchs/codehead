use super::place::{append_hunk, append_place};
use super::text::text_rows;
use super::{
    DESCRIPTION, Edit, HIDDEN, Kind, Line, Modifier, OverviewRows, Row, Span, Stop, Style, Sub, THREAD, Target,
    UnicodeWidthStr, gh, highlight, input_rows, theme,
};

/// The text of a comment and of the description: max. this many columns (a line reads in 1 look).
pub(super) const TEXT_CAP: usize = 80;
/// The columns a comment's panel has around its text: the edge left, the same room right.
pub(super) const PANEL_PAD: usize = 4;

/// The views row (comments, description, changes), then the rows of the view picked.
pub(super) fn append_view(overview: &mut OverviewRows<'_>) {
    let sub = overview.tab.map_or_default(|tab| tab.sub);
    let (line, _) = super::super::view_tabs(
        sub,
        overview.pr.threads.len(),
        overview.focus == Some(Stop::Subs),
        overview.wide,
    );
    let width = line.width() as u16;

    overview.rows.push(Row {
        line,
        stops: vec![(0, width, Stop::Subs)],
        input: 0,
        targets: Vec::new(),
    });
    overview.rows.push(Row::new(Line::raw("")));

    if overview.wide {
        append_pane_label(overview, "description");
        append_description(overview);
    } else if sub == Sub::Description {
        append_description(overview);
    } else {
        append_comments(overview);
    }
}

/// The right pane of a wide view: the comments under their label.
pub(super) fn append_comments_pane(overview: &mut OverviewRows<'_>) {
    append_pane_label(overview, &format!("comments {}", overview.pr.threads.len()));
    append_comments(overview);
}

fn append_pane_label(overview: &mut OverviewRows<'_>, label: &str) {
    overview
        .rows
        .push(Row::new(Line::styled(format!("  {label}"), theme::bold())));
    overview.rows.push(Row::new(Line::raw("")));
}

fn append_comments(overview: &mut OverviewRows<'_>) {
    // latest first, replies in the panel of their thread
    append_new_comment(overview);
    overview.rows.push(Row::new(Line::raw("")));

    for (index, thread) in overview.pr.threads.iter().enumerate() {
        append_thread(overview, index, thread);
    }
}

/// The keys of the comment with the focus (FOLDS: its panel or its text folds).
fn comment_hint(comment: &gh::Comment, folds: bool) -> String {
    let enter = if comment.mine {
        "  enter: edit / delete"
    } else if comment.kind == Kind::Line {
        "  enter: reply"
    } else {
        "  enter: quote in a reply"
    };

    if folds {
        format!("{enter} · space: fold")
    } else {
        enter.into()
    }
}

fn append_edit_input(overview: &mut OverviewRows<'_>) {
    if let Some((_, textarea)) = overview.edit {
        overview.rows.push(Row {
            line: Line::raw(""),
            stops: Vec::new(),
            input: input_rows(overview.width, textarea, false),
            targets: Vec::new(),
        });
    }
}

fn append_description(overview: &mut OverviewRows<'_>) {
    if let Some((Edit::Body, textarea)) = overview.edit {
        overview.rows.push(Row {
            line: Line::raw(""),
            stops: vec![(0, 0, Stop::Body)],
            input: input_rows(overview.width, textarea, false),
            targets: Vec::new(),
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

    for (line, targets) in text_rows(overview, DESCRIPTION, &overview.pr.body, room, &[Span::raw("  ")]) {
        overview.rows.push(Row {
            targets,
            ..Row::stop(line, Stop::Body)
        });
    }
}

/// 1 thread's panel: the bg of a file's rows in the changes view, 1 width for every row.
pub(super) struct Panel {
    pub(super) index: usize,
    pub(super) width: usize,
    /// The left edge: accent on the thread with the focus (as the open PR's row in the list).
    pub(super) edge: Span<'static>,
    /// A thread on the diff: its `path:line`.
    pub(super) on_line: Option<String>,
    /// A thread on the diff: the diff's rows down to its line.
    pub(super) hunk: String,
    state: &'static str,
    /// A resolved thread: its comments show (the reader opened it).
    resolved: Option<bool>,
    comments: usize,
}

impl Panel {
    /// LINE on the panel's bg, filled to its width; a click on it: STOP.
    pub(super) fn row(&self, line: Line<'static>, stop: Stop) -> Row {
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
                targets: Vec::new(),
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
        .map(|path| format!("{path}:{}", thread.line.unwrap_or(0)));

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
        hunk: thread.hunk.clone(),
        state,
        resolved: thread
            .resolved
            .then(|| overview.tab.is_none_or(|tab| tab.shows(thread))),
        comments: 1 + thread.replies.len(),
    }
}

fn append_thread(overview: &mut OverviewRows<'_>, index: usize, thread: &gh::Thread) {
    let panel = panel(overview, index, thread);

    let shown = if panel.resolved == Some(false) {
        1
    } else {
        panel.comments
    };

    for (position, comment) in std::iter::once(&thread.root)
        .chain(&thread.replies)
        .take(shown)
        .enumerate()
    {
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
            targets: Vec::new(),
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

    let hidden = if comment.minimized.is_empty() {
        String::new()
    } else {
        format!(" · hidden: {}", comment.minimized)
    };

    if position == 0 {
        let count = match (panel.resolved, panel.comments) {
            (Some(false), 2..) => format!(" · {} comments", panel.comments),
            _ => String::new(),
        };

        let rest = format!(
            " · {}{verdict}{}{count}{hidden}",
            gh::stamp(comment.created),
            panel.state
        );

        (who, rest)
    } else {
        (format!("↳ {who}"), format!(" · {}{hidden}", gh::stamp(comment.created)))
    }
}

fn append_comment(overview: &mut OverviewRows<'_>, panel: &Panel, position: usize, comment: &gh::Comment) {
    let stop = Stop::Comment(panel.index, position);
    let indent = if position == 0 { "" } else { "  " };

    let fold = comment_fold(overview, panel, position, comment);

    append_comment_head(overview, panel, position, comment, fold);

    if matches!(fold, Some((_, false))) {
        return;
    }

    if position == 0 {
        append_place(overview, panel);
        append_hunk(overview, panel);
    }

    let editing = matches!(overview.edit, Some((Edit::Change(edit_thread, edit_position, ..), _)) if *edit_thread == panel.index && *edit_position == position);

    if editing {
        append_edit_input(overview);
        return;
    }

    let prefix = [panel.edge.clone(), Span::raw(indent)];
    let room = panel.width.saturating_sub(PANEL_PAD + indent.width());

    for (line, targets) in text_rows(overview, comment.id, &comment.body, room, &prefix) {
        overview.rows.push(Row {
            targets,
            ..panel.row(line, stop)
        });
    }

    append_reactions(overview, panel, stop, comment);
}

/// The fold COMMENT's head row opens and closes, open?: a resolved thread's panel (`THREAD`),
/// the text of a comment GitHub hides (`HIDDEN`).
fn comment_fold(
    overview: &OverviewRows<'_>,
    panel: &Panel,
    position: usize,
    comment: &gh::Comment,
) -> Option<(usize, bool)> {
    if let Some(open) = panel.resolved.filter(|_| position == 0) {
        return Some((THREAD, open));
    }

    if comment.minimized.is_empty() {
        return None;
    }

    Some((HIDDEN, overview.tab.is_some_and(|tab| tab.unhidden(comment.id))))
}

/// The reactions on COMMENT, 1 row below its text.
fn append_reactions(overview: &mut OverviewRows<'_>, panel: &Panel, stop: Stop, comment: &gh::Comment) {
    let reactions: Vec<String> = comment
        .reactions
        .iter()
        .map(|(name, count)| {
            let emoji = match name.as_str() {
                "THUMBS_UP" => "👍",
                "THUMBS_DOWN" => "👎",
                "LAUGH" => "😄",
                "HOORAY" => "🎉",
                "CONFUSED" => "😕",
                "HEART" => "♥",
                "ROCKET" => "🚀",
                "EYES" => "👀",
                other => other,
            };

            format!("{emoji} {count}")
        })
        .collect();

    if reactions.is_empty() {
        return;
    }

    let indent = if matches!(stop, Stop::Comment(_, 0)) { "" } else { "  " };
    let line = Line::from(vec![
        panel.edge.clone(),
        Span::styled(format!("{indent}{}", reactions.join("  ")), theme::muted()),
    ]);

    overview.rows.push(panel.row(line, stop));
}

fn append_comment_head(
    overview: &mut OverviewRows<'_>,
    panel: &Panel,
    position: usize,
    comment: &gh::Comment,
    fold: Option<(usize, bool)>,
) {
    let stop = Stop::Comment(panel.index, position);
    let (who, rest) = comment_heading(comment, position, panel);
    let folds = fold.is_some() || crate::ui::markdown::fold_count(&comment.body) > 0;

    let hint = if overview.focus == Some(stop) {
        comment_hint(comment, folds)
    } else {
        String::new()
    };

    let mark = match fold {
        Some((_, true)) => "▼ ",
        Some((_, false)) => "▶ ",
        None => "",
    };

    let name = Style::default()
        .fg(if comment.mine {
            theme::pal().info()
        } else {
            theme::pal().text
        })
        .add_modifier(Modifier::BOLD);
    let room = panel
        .width
        .saturating_sub(PANEL_PAD + mark.width() + who.width() + hint.width());

    let line = Line::from(vec![
        panel.edge.clone(),
        Span::styled(mark, theme::muted()),
        Span::styled(who, highlight(overview.focus, stop, name)),
        Span::styled(
            crate::ui::thread_card::fit(&rest, room),
            highlight(overview.focus, stop, theme::muted()),
        ),
        Span::styled(hint, theme::muted()),
    ]);
    let head = panel.row(line, stop);
    let targets = fold
        .map(|(kind, _)| (0, head.line.width() as u16, Target::Fold(comment.id, kind)))
        .into_iter()
        .collect();

    overview.rows.push(Row { targets, ..head });
}
