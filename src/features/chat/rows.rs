use super::{
    Ask, Color, Drawn, Fold, Hit, Line, Modifier, Picker, Row, Span, Style, Sub, Thoughts, UnicodeWidthStr, markdown,
    memo, theme,
};

/// Rows of the report of subagent SUB (a message of its master), BAR before each: `↳ subagent
/// “what” · done · 2m10s`, then the report (folded to 6 lines, KEY opens it) or why it ended (lost:
/// a `pick up` row: the master goes on from the subagent's context).
pub(super) fn sub_rows(
    drawn: &mut Drawn,
    subagent: &Sub,
    sub: usize,
    key: usize,
    fold: &Fold,
    width: usize,
    bar: &[Span<'static>],
) {
    let pal = theme::pal();
    let state = subagent.state.as_deref().unwrap_or("running");

    let color = match state {
        "done" => pal.success(),
        "stopped" => pal.subtext0,
        _ => pal.error(),
    };

    let secs = subagent.end.saturating_sub(subagent.start) / 1000;

    let took = if secs >= 60 {
        format!("{}m{:02}s", secs / 60, secs % 60)
    } else {
        format!("{secs}s")
    };

    let head = [
        bar.to_vec(),
        vec![
            Span::styled("↳ subagent ", theme::accent()),
            Span::styled(format!("“{}”", subagent.description), theme::bold()),
            Span::styled(if subagent.resumed { " · resumed · " } else { " · " }, theme::muted()),
            Span::styled(
                state.to_string(),
                Style::default().fg(color).add_modifier(Modifier::BOLD),
            ),
            Span::styled(format!(" · {took}"), theme::muted()),
        ],
    ]
    .concat();

    drawn.rows.push(Row::plain(Line::from(head)));
    drawn.rows.push(Row::plain(Line::from(bar.to_vec())));

    match state {
        "lost" | "stopped" => {
            lost_rows(drawn, subagent, sub, width, bar, state, color);
        }
        _ => {
            report_rows(drawn, subagent, key, fold, width, bar);
        }
    }
}

fn report_rows(drawn: &mut Drawn, subagent: &Sub, key: usize, fold: &Fold<'_>, width: usize, bar: &[Span<'static>]) {
    let lines: Vec<&str> = subagent.result.trim_end().lines().collect();
    let open = fold.run(key);
    let long = lines.len() > 6;

    let text = if long && !open {
        lines[..6].join("\n")
    } else {
        subagent.result.trim_end().to_string()
    };

    let text_at = drawn.rows.len();

    drawn.rows.extend(memo::markdown(&text, width, bar));

    if long {
        drawn.body(text_at, Hit::Run(key));
        let at = drawn.rows.len();

        let label = if open {
            "▾ fold the report".to_string()
        } else {
            format!("▸ {} more lines (click)", lines.len() - 6)
        };

        drawn.rows.push(Row::plain(Line::from(
            [bar.to_vec(), vec![Span::styled(label, theme::muted())]].concat(),
        )));
        drawn.hits.insert(at, Hit::Run(key));
    }
}

fn lost_rows(
    drawn: &mut Drawn,
    subagent: &Sub,
    sub: usize,
    width: usize,
    bar: &[Span<'static>],
    state: &str,
    color: Color,
) {
    let why = if state == "stopped" {
        "stopped by the owner".to_string()
    } else {
        format!("ended without a report: {}", subagent.result)
    };

    drawn
        .rows
        .extend(markdown::plain(&why, width, Style::default().fg(color), bar));

    if state == "lost" {
        let at = drawn.rows.len();
        let pre = [bar.to_vec(), vec![Span::styled("↻ ", theme::accent())]].concat();

        drawn.rows.extend(markdown::plain(
            &format!(
                "pick up: {} goes on from this subagent's context (click)",
                subagent.master
            ),
            width,
            theme::accent(),
            &pre,
        ));

        for i in at..drawn.rows.len() {
            drawn.hits.insert(i, Hit::PickUp(sub));
        }
    }
}
/// Rows of the thoughts above a message (fold KEY), BAR before each: `▸ ∴ 1st line…` folded,
/// `▾ ∴ text` open (each thought wrapped). Clickable.
pub(super) fn thought_rows(
    drawn: &mut Drawn,
    thoughts: &[String],
    key: usize,
    fold: &Fold,
    width: usize,
    bar: &[Span<'static>],
) {
    if thoughts.is_empty() || fold.thoughts == Thoughts::Hidden {
        return;
    }

    let italic = theme::muted().add_modifier(Modifier::ITALIC);
    let open = fold.thought(key);
    let at = drawn.rows.len();

    if open {
        open_thought_rows(drawn, thoughts, fold, width, bar, italic);
    } else {
        let first = thoughts[0]
            .lines()
            .find(|line| !line.trim().is_empty())
            .unwrap_or_default();

        let more = if thoughts.len() > 1 {
            format!(" · {} thoughts", thoughts.len())
        } else {
            String::new()
        };

        let room = width.saturating_sub(bar.iter().map(|span| span.content.width()).sum::<usize>() + 4 + more.width());

        let cut: String = if first.width() > room {
            first.chars().take(room.saturating_sub(1)).collect::<String>() + "…"
        } else {
            first.to_string()
        };

        drawn.rows.push(Row::plain(Line::from(
            [
                bar.to_vec(),
                vec![
                    Span::styled("▸ ∴ ", theme::muted()),
                    Span::styled(cut, italic),
                    Span::styled(more, theme::muted()),
                ],
            ]
            .concat(),
        )));
    }

    if fold.thoughts != Thoughts::Open {
        for i in at..drawn.rows.len() {
            drawn.hits.insert(i, Hit::Thought(key));
        }
    }
}

fn open_thought_rows(
    drawn: &mut Drawn,
    thoughts: &[String],
    fold: &Fold<'_>,
    width: usize,
    bar: &[Span<'static>],
    italic: Style,
) {
    for (i, thought) in thoughts.iter().enumerate() {
        let mark = if i == 0 && fold.thoughts != Thoughts::Open {
            "▾ ∴ "
        } else {
            "  ∴ "
        };

        let first = [bar.to_vec(), vec![Span::styled(mark, theme::muted())]].concat();
        let mut rows = markdown::plain(thought, width, italic, &first);

        for row in rows.iter_mut().skip(1) {
            row.line.spans[bar.len()] = Span::raw("    ");
        }

        drawn.rows.extend(rows);
    }
}
/// The thoughts of a run (open: interleaved with its calls; Open setting: also under a folded run).
pub(super) fn run_thought_rows(
    drawn: &mut Drawn,
    thoughts: &[(usize, String)],
    before: usize,
    width: usize,
    bar: &[Span<'static>],
) {
    let italic = theme::muted().add_modifier(Modifier::ITALIC);

    for (_, thought) in thoughts.iter().filter(|(calls_before, _)| *calls_before == before) {
        let first = [bar.to_vec(), vec![Span::styled("∴ ", theme::muted())]].concat();
        let rest = [bar.to_vec(), vec![Span::raw("  ")]].concat();
        let mut rows = markdown::plain(thought, width, italic, &first);

        for row in rows.iter_mut().skip(1) {
            row.line.spans.splice(..=bar.len(), rest.clone());
        }

        drawn.rows.extend(rows);
    }
}
/// The rows of open ask A (answered questions, the shown one, its rows: clickable, the hint),
/// BAR before each. ASK: the view's picker of A.
pub(super) fn ask_rows(drawn: &mut Drawn, open_ask: &Ask, width: usize, bar: &[Span<'static>], ask: &Picker) {
    // an ask of a subagent: whose it is
    if let Some(sub) = open_ask.input["_subagent"].as_str() {
        drawn.rows.extend(markdown::plain(
            &format!("from subagent “{sub}” of {}", open_ask.agent),
            width,
            theme::accent(),
            bar,
        ));
    }

    let questions = open_ask.questions();
    let multi = questions.get(ask.question).is_some_and(|question| question.3);

    if let Some((question, header, _, _)) = questions.get(ask.question) {
        // the questions before / after: answered ones with their answer
        question_rows(
            drawn,
            open_ask,
            width,
            bar,
            ask,
            QuestionTabs {
                questions: &questions,
                question,
                header,
            },
        );
    } else {
        drawn
            .rows
            .extend(markdown::plain(&open_ask.summary(), width, theme::bold(), bar));

        if let Some(cmd) = open_ask.input["command"].as_str() {
            drawn.rows.extend(markdown::plain(
                &format!("$ {cmd}"),
                width,
                theme::fg(theme::pal().info()),
                bar,
            ));
        }

        if let Some(plan) = open_ask.input["plan"].as_str() {
            drawn.rows.extend(markdown::markdown(plan, width, bar));
        }
    }

    let choices = ask.rows(open_ask);

    for (i, row) in choices.iter().enumerate() {
        drawn
            .rows
            .push(segment_border(if i == 0 { ("┌", "┐") } else { ("├", "┤") }, width, bar));
        choice_rows(drawn, width, bar, ask, multi, i, row);
    }

    if !choices.is_empty() {
        drawn.rows.push(segment_border(("└", "┘"), width, bar));
    }

    drawn
        .rows
        .extend(markdown::plain(&ask.hint(open_ask), width, theme::muted(), bar));
}

fn question_rows(
    drawn: &mut Drawn,
    open_ask: &Ask,
    width: usize,
    bar: &[Span<'static>],
    ask: &Picker,
    context: QuestionTabs<'_>,
) {
    let QuestionTabs {
        questions,
        question,
        header,
    } = context;

    if questions.len() > 1 {
        question_tabs_row(drawn, open_ask, width, bar, ask, questions);
    } else if !header.is_empty() {
        drawn.rows.extend(markdown::plain(header, width, theme::muted(), bar));
    }

    drawn.rows.extend(markdown::plain(question, width, theme::bold(), bar));
}

fn question_tabs_row(
    drawn: &mut Drawn,
    open_ask: &Ask,
    width: usize,
    bar: &[Span<'static>],
    ask: &Picker,
    questions: &[super::ask::Question],
) {
    let answered = ask.answered(open_ask);

    let tabs: Vec<String> = questions
        .iter()
        .enumerate()
        .map(|(i, (question, header, ..))| {
            let name = if header.is_empty() {
                format!("{}", i + 1)
            } else {
                header.clone()
            };

            let done = answered.iter().any(|(asked, _)| asked == question);

            match (i == ask.question, done) {
                (true, _) => format!("[{name}]"),
                (false, true) => format!("{name} ✓"),
                (false, false) => name,
            }
        })
        .collect();

    drawn.rows.extend(markdown::plain(
        &format!("{} · {}/{}", tabs.join(" · "), ask.question + 1, questions.len()),
        width,
        theme::muted(),
        bar,
    ));
}

/// The border above / below a choice: the left CORNERS one, a line, the right one.
fn segment_border(corners: (&'static str, &'static str), width: usize, bar: &[Span<'static>]) -> Row {
    let bar_width: usize = bar.iter().map(|span| span.content.width()).sum();
    let mut line = bar.to_vec();

    line.push(Span::styled(corners.0, theme::line()));
    line.push(Span::styled(
        "─".repeat(width.saturating_sub(bar_width + 2)),
        theme::line(),
    ));
    line.push(Span::styled(corners.1, theme::line()));

    Row::plain(Line::from(line))
}

/// ROW of a choice, closed: spaces up to the right border of its segment, at WIDTH.
fn close_choice(row: &mut Row, width: usize) {
    let used = crate::ui::padding::width(&row.line);

    row.line
        .spans
        .push(Span::raw(crate::ui::padding::spaces(width.saturating_sub(used + 1))));
    row.line.spans.push(Span::styled("│", theme::line()));
}

/// Choice I as 1 segment: its label, below it the description in the label's column. The
/// focused one: its left border on the accent, as the cursor card of the threads menu.
fn choice_rows(
    drawn: &mut Drawn,
    width: usize,
    bar: &[Span<'static>],
    ask: &Picker,
    multi: bool,
    i: usize,
    row: &super::ask::Row,
) {
    let focused = row.cursor && ask.focus;

    // multi: a box per row; single: a dot on the answer given before (←)
    let mark = match (multi, row.picked) {
        (true, true) => "[x] ",
        (true, false) => "[ ] ",
        (false, true) => "● ",
        (false, false) => "",
    };

    let number = format!("{mark}{}. ", i + 1);
    let empty_other = row.other && row.label.is_empty() && !focused;

    let label = match (row.other, empty_other) {
        (true, true) => "Other: type an answer".to_string(),
        (true, false) => format!("Other: {}{}", row.label, if focused { "▏" } else { "" }),
        (false, _) => row.label.clone(),
    };

    let style = match (empty_other, focused) {
        (true, _) => theme::muted(),
        (false, true) => theme::accent_bold(),
        (false, false) => theme::text(),
    };

    let edge = if focused {
        Span::styled(" ", theme::fg(theme::pal().on_accent).bg(theme::pal().accent))
    } else {
        Span::styled("│", theme::line())
    };

    let pre = [bar.to_vec(), vec![edge, Span::raw(" ")]].concat();
    let at = drawn.rows.len();

    // 2 cells at the right: a space, the segment's right border
    let room = width.saturating_sub(2);
    let mut rows = markdown::plain(&format!("{number}{label}"), room, style, &pre);

    if !row.desc.is_empty() {
        let indent = [pre, vec![Span::raw(" ".repeat(number.width()))]].concat();

        rows.extend(markdown::plain(&row.desc, room, theme::muted(), &indent));
    }

    for (offset, row) in rows.iter_mut().enumerate() {
        close_choice(row, width);
        drawn.hits.insert(at + offset, Hit::Choice(i));
    }

    drawn.rows.extend(rows);
}

#[derive(Clone, Copy)]
pub(super) struct QuestionTabs<'render> {
    pub(super) questions: &'render [super::ask::Question],
    pub(super) question: &'render str,
    pub(super) header: &'render str,
}
