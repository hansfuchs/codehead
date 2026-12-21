use super::{
    Ask, Drawn, Fold, Hit, Line, Modifier, Picker, Row, Span, Style, Thoughts, UnicodeWidthStr, markdown, theme,
};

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

        // a plan to leave plan mode for, the evidence of a sequence's wait
        if let Some(plan) = open_ask.input["plan"].as_str().or(open_ask.input["evidence"].as_str()) {
            drawn.rows.extend(markdown::markdown(plan, width, bar));
        }
    }

    for (i, row) in ask.rows(open_ask).iter().enumerate() {
        choice_rows(drawn, width, bar, ask, multi, i, row);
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

/// ROW of a choice, filled to WIDTH; the FOCUSED one: on the accent from the bar on, as the
/// cursor row of a list.
fn close_choice(row: &mut Row, width: usize, bar: usize, focused: bool) {
    let used = crate::ui::padding::width(&row.line);

    row.line
        .spans
        .push(Span::raw(crate::ui::padding::spaces(width.saturating_sub(used))));

    if focused {
        for span in row.line.spans.iter_mut().skip(bar) {
            span.style = theme::pill().add_modifier(Modifier::BOLD);
        }
    }
}

/// Choice I: its label, below it the description in the label's column.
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

    let style = if empty_other { theme::muted() } else { theme::text() };
    let pre = [bar.to_vec(), vec![Span::raw("  ")]].concat();
    let at = drawn.rows.len();

    // 1 cell at the right stays empty
    let room = width.saturating_sub(1);
    let mut rows = markdown::plain(&format!("{number}{label}"), room, style, &pre);

    if !row.desc.is_empty() {
        let indent = [pre, vec![Span::raw(" ".repeat(number.width()))]].concat();

        rows.extend(markdown::plain(&row.desc, room, theme::muted(), &indent));
    }

    for (offset, row) in rows.iter_mut().enumerate() {
        close_choice(row, width, bar.len(), focused);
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
