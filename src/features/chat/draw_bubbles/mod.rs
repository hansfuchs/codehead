use self::messages::{BubbleAgentContext, BubbleAnswerContent, BubbleAnswerLayout};
use crate::ui::padding;

use super::prefix::{Checkpoint, State};
use super::{
    Call, Color, Colors, Drawn, Fold, HashMap, Hit, Item, Line, Modifier, Open, Picker, Row, Span, Style, Thoughts,
    Thread, Wave, ask_rows, ask_title, box_style, call_summary, clock, color_of, edits_row, fill_bg, guard_rows,
    head_row, kid_rows, kid_tag, markdown, memo, minute_divider, name_row, note_rows, owner_bubble, run_lines,
    run_secs, run_thought_rows, shell_rows, sub_rows, theme, thought_count, thought_rows, tool_label,
};

/// Columns of an agent's box at most: lines past it are hard to read on a wide screen.
pub(super) const AGENT_WIDTH: usize = 120;

pub(super) fn draw_bubbles(
    thread: &Thread,
    width: u16,
    colors: &Colors,
    roster: &[(String, String)],
    fold: &Fold,
    ask: &Picker,
    (checkpoint, start): (Checkpoint, Option<(Drawn, State, usize)>),
) -> Drawn {
    // the owner's bubbles: right-aligned in the whole stream; the agents' boxes: max. AGENT_WIDTH
    let full = usize::from(width.max(12));
    let width = full.min(AGENT_WIDTH);

    // content width right of the box's 2 columns of padding
    let inner = width - 2;

    // the earlier turns' rows of the last frame (`prefix`), else from the 1st item
    let (mut drawn, mut cur, from) = match start {
        Some((drawn, State::Bubbles(cur), from)) => (drawn, cur, from),
        _ => (Drawn::default(), None, 0),
    };

    if from == 0 {
        memo::warm_markdown(bubble_jobs(thread, colors, (full, width)));
    }

    let close = |drawn: &mut Drawn, cur: &mut Option<Open>| close_bubble(width, drawn, cur);

    let gap = |drawn: &mut Drawn| {
        if !drawn.rows.is_empty() {
            drawn.rows.push(Row::plain(Line::raw("")));
        }
    };

    // last item of each agent at work: its box gets the wave, unless a message or an answer came
    // after it (a new turn: 0 output yet, the wave goes into a box of its own at the end)
    let last_of = last_working_items(thread);

    for (idx, item) in thread.items.iter().enumerate().skip(from) {
        checkpoint.mark(idx, &mut drawn, || State::Bubbles(cur.clone()));

        // an item outside the open box: the box closes first (its bottom border: its last item's)
        draw_bubble_item(
            BubbleRenderContext {
                thread,
                colors,
                roster,
                fold,
                full,
                width,
                inner,
                last_of: &last_of,
            },
            &mut drawn,
            &mut cur,
            close,
            gap,
            idx,
            item,
        );
    }

    close(&mut drawn, &mut cur);

    // agents at work with 0 output in this turn yet: 0 box (their header card shows the work);
    // the box comes with the 1st output (live text included)
    // the 1st open ask: a yellow box below everything, its choices clickable
    finish_draw_bubbles(
        thread,
        colors,
        ask,
        BubbleFinishLayout { width, inner, drawn },
        close,
        gap,
    )
}

fn close_row(width: usize, border: Style, row: &mut Row) {
    let row_width = padding::width(&row.line);

    if row_width < width {
        row.line
            .spans
            .push(Span::styled(padding::spaces(width - row_width), border));
    }

    fill_bg(row, border.bg, 0);
}

fn draw_bubble_item(
    context: BubbleRenderContext<'_>,
    drawn: &mut Drawn,
    cur: &mut Option<Open>,
    close: impl Fn(&mut Drawn, &mut Option<Open>),
    gap: impl Fn(&mut Drawn),
    idx: usize,
    item: &Item,
) {
    let joins = match item {
        Item::Text { text, thoughts, .. }
            if text.trim().is_empty() && (thoughts.is_empty() || context.fold.thoughts == Thoughts::Hidden) =>
        {
            true
        }
        Item::Text { agent, .. } | Item::Run { agent, .. } | Item::Sub { agent, .. } => {
            cur.as_ref().and_then(|open| open.agent.as_deref()) == Some(agent.as_str())
        }
        _ => false,
    };

    if !joins {
        close(drawn, cur);
    }

    drawn.starts.push(drawn.rows.len());

    match item {
        Item::Prompt { from, to, text, ts } if from == "owner" => {
            close(drawn, cur);
            gap(drawn);

            owner_bubble(drawn, context.full, text, &to_note(to), *ts);
        }
        Item::Settled { .. } => {
            render_bubble_settled(&context, drawn, cur, &close, &gap, idx, item);
        }
        Item::Prompt { .. } => {
            render_bubble_prompt(&context, drawn, cur, &close, &gap, idx, item);
        }
        // only thoughts, hidden: 0 rows
        Item::Text { text, thoughts, .. }
            if text.trim().is_empty() && (thoughts.is_empty() || context.fold.thoughts == Thoughts::Hidden) => {}
        Item::Text { .. } | Item::Run { .. } | Item::Sub { .. } => {
            render_bubble_text_run_sub(&context, drawn, cur, &close, &gap, idx, item);
        }
        Item::Kid { .. } => {
            render_bubble_kid(&context, drawn, cur, &close, &gap, idx, item);
        }
        Item::Shell { .. } => {
            render_bubble_shell(&context, drawn, cur, &close, &gap, idx, item);
        }
        Item::Edits { .. } => {
            render_bubble_edits(&context, drawn, cur, &close, &gap, idx, item);
        }
        Item::Note { .. } => {
            render_bubble_note(&context, drawn, cur, &close, &gap, idx, item);
        }
        Item::Guard { .. } => {
            render_bubble_guard(&context, drawn, cur, &close, &gap, idx, item);
        }
    }
}

fn draw_note_bubble(
    context: BubbleNoteContext<'_>,
    close: impl Fn(&mut Drawn, &mut Option<Open>),
    gap: impl Fn(&mut Drawn),
    item: &Item,
    agent: &str,
    text: &str,
    color: Color,
) {
    let BubbleNoteContext {
        thread,
        colors,
        roster,
        width,
        drawn,
        cur,
    } = context;

    close(drawn, cur);
    gap(drawn);
    drawn.rows.extend(note_rows(
        thread,
        item,
        (agent, color_of(colors, agent)),
        (text, color),
        roster,
        width,
    ));
}

fn finish_draw_bubbles(
    thread: &Thread,
    colors: &HashMap<String, Color>,
    ask: &Picker,
    context: BubbleFinishLayout,
    close: impl Fn(&mut Drawn, &mut Option<Open>),
    gap: impl Fn(&mut Drawn),
) -> Drawn {
    let BubbleFinishLayout {
        width,
        inner,
        mut drawn,
    } = context;

    if let Some(open_ask) = thread.asks.first() {
        gap(&mut drawn);
        let attention = theme::pal().attention();
        let border = box_style(attention);
        let name = ask_title(thread, color_of(colors, &open_ask.agent), theme::fg(attention));
        let top = head_row(width, border, name, "");

        let mut cur = Some(Open {
            start: drawn.rows.len(),
            border,
            agent: None,
            minute: String::new(),
            name: Vec::new(),
            wave: None,
        });

        drawn.rows.push(top);
        let bar = [Span::styled("  ", border)];

        ask_rows(&mut drawn, open_ask, inner, &bar, ask);
        close(&mut drawn, &mut cur);
    }

    drawn
}

mod messages;
use messages::{draw_agent_bubble, draw_settled_bubble};

#[derive(Clone, Copy)]
pub(super) struct BubbleRenderContext<'render> {
    pub(super) thread: &'render Thread,
    pub(super) colors: &'render HashMap<String, Color>,
    pub(super) roster: &'render [(String, String)],
    pub(super) fold: &'render Fold<'render>,
    /// The stream's columns (the owner's bubbles).
    pub(super) full: usize,
    /// An agent's box: max. `AGENT_WIDTH`.
    pub(super) width: usize,
    pub(super) inner: usize,
    pub(super) last_of: &'render HashMap<&'render str, usize>,
}

pub(super) struct BubbleNoteContext<'render> {
    pub(super) thread: &'render Thread,
    pub(super) colors: &'render HashMap<String, Color>,
    pub(super) roster: &'render [(String, String)],
    pub(super) width: usize,
    pub(super) drawn: &'render mut Drawn,
    pub(super) cur: &'render mut Option<Open>,
}

pub(super) struct BubbleFinishLayout {
    pub(super) width: usize,
    pub(super) inner: usize,
    pub(super) drawn: Drawn,
}

fn close_bubble(width: usize, drawn: &mut Drawn, cur: &mut Option<Open>) {
    let Some(open) = cur.take() else { return };

    // 1 blank row above the name row and 1 below it (0 below the 1st row)
    drawn.rows.push(Row::plain(Line::raw("")));

    for row in &mut drawn.rows[open.start..] {
        close_row(width, open.border, row);
    }

    if open.name.is_empty() {
        return;
    }

    let room = open.wave.map_or(0, |_| super::progress::room(width));
    let (mut bottom, wave_at) = name_row(width, open.border, open.name, usize::from(room));

    fill_bg(&mut bottom, open.border.bg, 0);

    let border = open.border;

    if let (Some(color), Some(agent)) = (open.wave, open.agent) {
        drawn.waves.push(Wave {
            row: drawn.rows.len(),
            col: wave_at,
            color,
            agent,
            room,
            border: open.border,
        });
    }

    drawn.rows.push(bottom);

    let mut below = Row::plain(Line::raw(""));

    close_row(width, border, &mut below);
    drawn.rows.push(below);
}

/// The note in an owner bubble's top border: its recipients when more than 1.
fn to_note(to: &[String]) -> String {
    if to.len() > 1 {
        format!("→ {}", to.join(", "))
    } else {
        String::new()
    }
}

/// The markdown bodies of a full draw (`memo::warm_markdown`): the owner's messages and the
/// agents' texts, each as its bubble lays it out.
fn bubble_jobs<'text>(thread: &'text Thread, colors: &Colors, (full, width): (usize, usize)) -> Vec<memo::Job<'text>> {
    thread
        .items
        .iter()
        .filter_map(|item| match item {
            Item::Prompt { from, to, text, ts } if from == "owner" => {
                Some(super::bubbles::owner_job(full, text, &to_note(to), *ts))
            }
            Item::Text { agent, text, .. } if !text.trim().is_empty() => {
                let bar = vec![Span::styled("  ", messages::agent_border(colors, agent))];

                Some((text.as_str(), width - 2, bar))
            }
            _ => None,
        })
        .collect()
}

fn last_working_items(thread: &Thread) -> HashMap<&str, usize> {
    let last_of: HashMap<&str, usize> = thread
        .items
        .iter()
        .enumerate()
        .filter_map(|(i, item)| match item {
            Item::Text { agent, .. } | Item::Run { agent, .. } | Item::Sub { agent, .. } => Some((agent.as_str(), i)),
            _ => None,
        })
        .collect();
    let turn_at = thread
        .items
        .iter()
        .rposition(|item| matches!(item, Item::Prompt { .. } | Item::Settled { .. }));

    last_of
        .into_iter()
        .filter(|&(_, last)| turn_at.is_none_or(|turn| last > turn))
        .collect()
}

mod routes;
use routes::{
    render_bubble_edits, render_bubble_guard, render_bubble_kid, render_bubble_note, render_bubble_prompt,
    render_bubble_settled, render_bubble_shell, render_bubble_text_run_sub,
};
