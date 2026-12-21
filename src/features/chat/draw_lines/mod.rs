use self::messages::{AnswerContent, LineMessageContext, TextContent};
use super::prefix::{Checkpoint, State};
use super::{
    Attachment, Color, Colors, Drawn, Fold, HashMap, Item, Line, Message, Picker, Row, Run, Span, Style, Thoughts,
    Thread, UnicodeWidthStr, ask_rows, ask_title, attachments, badge, clip_row, clock, color_of, draw_note, guard_rows,
    kid_rows, kid_tag, link_markers, markdown, memo, sections, shell_rows, theme, thought_rows,
};

/// The agents' message bodies of a full draw (`memo::warm_markdown`), as `draw_message_lines` lays them out.
fn line_jobs<'text>(thread: &'text Thread, colors: &Colors, width: usize) -> Vec<memo::Job<'text>> {
    thread
        .items
        .iter()
        .filter_map(|item| match item {
            Item::Text { agent, text, .. } if !text.trim().is_empty() => Some((
                text.as_str(),
                width,
                vec![Span::styled("│ ", Style::default().fg(color_of(colors, agent)))],
            )),
            _ => None,
        })
        .collect()
}

pub(super) fn draw_lines(
    thread: &Thread,
    width: u16,
    colors: &Colors,
    roster: &[(String, String)],
    fold: &Fold,
    ask: &Picker,
    (checkpoint, start): (Checkpoint, Option<(Drawn, State, usize)>),
) -> Drawn {
    let width = usize::from(width.max(10));
    let blank = |drawn: &mut Drawn| drawn.rows.push(Row::plain(Line::raw("")));

    // the earlier turns' rows of the last frame (`prefix`), else from the 1st item; LAST_AGENT
    // and the minute of its last item (a later one gets `│ ── 13:42`)
    let (mut drawn, mut last_agent, mut minute, from) = match start {
        Some((drawn, State::Lines(agent, minute), from)) => (drawn, agent, minute, from),
        _ => (Drawn::default(), None, String::new(), 0),
    };

    if from == 0 {
        memo::warm_markdown(line_jobs(thread, colors, width));
    }

    let divider = |drawn: &mut Drawn, color: Color, at: &str| {
        let fill = width.saturating_sub(2 + at.width() + 1);

        drawn.rows.push(Row::plain(Line::from(vec![
            Span::styled("│ ", Style::default().fg(color)),
            Span::styled("─".repeat(fill), theme::line()),
            Span::styled(format!(" {at}"), theme::muted()),
        ])));
        drawn
            .rows
            .push(Row::plain(Line::from(Span::styled("│", Style::default().fg(color)))));
    };

    for (idx, item) in thread.items.iter().enumerate().skip(from) {
        checkpoint.mark(idx, &mut drawn, || State::Lines(last_agent.clone(), minute.clone()));
        draw_line_item(
            LineRenderContext {
                thread,
                colors,
                roster,
                fold,
                width,
                drawn: &mut drawn,
                last_agent: &mut last_agent,
                minute: &mut minute,
            },
            blank,
            divider,
            (idx, item),
        );
    }

    // the 1st open ask: below everything, its choices clickable
    finish_draw_lines(thread, colors, ask, width, drawn, blank)
}

fn draw_line_item(
    mut context: LineRenderContext<'_>,
    blank: impl Fn(&mut Drawn),
    divider: impl Fn(&mut Drawn, Color, &str),
    (idx, item): (usize, &Item),
) {
    context.drawn.starts.push(context.drawn.rows.len());

    match item {
        Item::Prompt { from, to, text, ts } if from == "owner" => {
            draw_owner_prompt(context.width, context.drawn, blank, context.last_agent, to, text, *ts);
        }
        // the owner's alone is in this form
        Item::Prompt { .. } => {}
        Item::Message(message) => draw_agent_message(&mut context, &blank, idx, message),
        // only thoughts, hidden: 0 rows
        Item::Text { text, thoughts, .. }
            if text.trim().is_empty() && (thoughts.is_empty() || context.fold.thoughts == Thoughts::Hidden) => {}
        Item::Text { .. } => {
            render_line_text(&mut context, &blank, &divider, item);
        }
        Item::Run(run) if sections::is_silent(context.thread, context.fold, idx, run) => {}
        Item::Run(run) => draw_run_item(&mut context, &blank, idx, run),
        Item::Sub { agent, sub, ts, key } => {
            let color = color_of(context.colors, agent);

            blank(context.drawn);
            context
                .drawn
                .rows
                .push(Row::plain(Line::from(badge(agent, color, *ts))));
            draw_subagent_end(&mut context, (idx, color), *sub, *key);
        }
        Item::Kid { .. } => {
            render_line_kid(&mut context, &blank, &divider, item);
        }
        Item::Shell { .. } => {
            render_line_shell(&mut context, &blank, &divider, item);
        }
        Item::Note(note) => {
            draw_note(context.drawn, note, context.fold, context.width);
            *context.last_agent = None;
        }
        Item::Guard { agent, refs, later } => {
            context.drawn.rows.extend(guard_rows(agent, refs, later, context.width));
            *context.last_agent = None;
        }
        Item::House(house) => {
            let site = sections::Site {
                thread: context.thread,
                fold: context.fold,
                item: idx,
                width: context.width,
                margin: vec![Span::raw("  ")],
            };

            sections::draw_house(&site, context.drawn, house);
            *context.last_agent = None;
        }
        Item::Settled { .. } => {
            render_line_settled(&mut context, &blank, &divider, item);
        }
    }
}

fn draw_agent_message(context: &mut LineRenderContext<'_>, blank: &impl Fn(&mut Drawn), idx: usize, message: &Message) {
    let color = color_of(context.colors, &message.from);

    if !sections::follows_message(context.thread, idx) {
        blank(context.drawn);
    }

    let site = sections::Site {
        thread: context.thread,
        fold: context.fold,
        item: idx,
        width: context.width,
        margin: vec![Span::styled("┆ ", Style::default().fg(color))],
    };

    sections::draw_message(&site, context.drawn, message, color);
    *context.last_agent = None;
}

fn draw_subagent_end(context: &mut LineRenderContext<'_>, (idx, color): (usize, Color), sub: usize, key: usize) {
    let site = sections::Site {
        thread: context.thread,
        fold: context.fold,
        item: idx,
        width: context.width,
        margin: vec![Span::styled("│ ", Style::default().fg(color))],
    };

    sections::draw_sub(&site, context.drawn, sub, key);
    *context.last_agent = None;
}

fn finish_draw_lines(
    thread: &Thread,
    colors: &HashMap<String, Color>,
    ask: &Picker,
    width: usize,
    mut drawn: Drawn,
    blank: impl Fn(&mut Drawn),
) -> Drawn {
    if let Some(open_ask) = thread.asks.first() {
        blank(&mut drawn);
        let edge = theme::fg(theme::pal().attention());
        let mut title = vec![Span::styled("┃ ", edge)];

        title.extend(ask_title(thread, color_of(colors, &open_ask.agent), edge));
        drawn.rows.push(Row::plain(Line::from(title)));
        ask_rows(&mut drawn, open_ask, width, &[Span::styled("┃ ", edge)], ask);
    }

    drawn
}

/// The row of RUN and what is open under it: under the agent's name, 0 rows between 2 of them.
fn draw_run_item(context: &mut LineRenderContext<'_>, blank: &impl Fn(&mut Drawn), idx: usize, run: &Run) {
    let color = color_of(context.colors, &run.agent);
    let margin = vec![Span::styled("│ ", Style::default().fg(color))];

    if context.last_agent.as_deref() != Some(&run.agent) {
        blank(context.drawn);
        context
            .drawn
            .rows
            .push(Row::plain(Line::from(badge(&run.agent, color, run.start))));
        *context.last_agent = Some(run.agent.clone());
        *context.minute = clock(run.start);
    } else if !sections::follows_run(context.thread, context.fold, idx) {
        context.drawn.rows.push(Row::plain(Line::from(margin.clone())));
    }

    let site = sections::Site {
        thread: context.thread,
        fold: context.fold,
        item: idx,
        width: context.width,
        margin,
    };

    sections::draw(&site, context.drawn, run);
}

mod messages;
use messages::{draw_message_lines, draw_owner_prompt, draw_settled_line};

pub(super) struct LineRenderContext<'render> {
    pub(super) thread: &'render Thread,
    pub(super) colors: &'render HashMap<String, Color>,
    pub(super) roster: &'render [(String, String)],
    pub(super) fold: &'render Fold<'render>,
    pub(super) width: usize,
    pub(super) drawn: &'render mut Drawn,
    pub(super) last_agent: &'render mut Option<String>,
    pub(super) minute: &'render mut String,
}

mod routes;
use routes::{render_line_kid, render_line_settled, render_line_shell, render_line_text};
