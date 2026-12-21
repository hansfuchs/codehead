use super::{
    Color, Drawn, Fold, HashMap, Item, Line, Modifier, Open, Row, Run, Span, Style, Thread, box_style, clock, color_of,
    head_row, markdown, memo, minute_divider, owner_bubble, sections, theme, thought_rows,
};

pub(super) fn draw_settled_bubble(
    layout: BubbleAnswerLayout<'_>,
    close: impl Fn(&mut Drawn, &mut Option<Open>),
    gap: impl Fn(&mut Drawn),
    content: BubbleAnswerContent<'_>,
) {
    let BubbleAnswerLayout {
        colors,
        width,
        inner,
        drawn,
        cur,
    } = layout;

    let BubbleAnswerContent {
        agent,
        question,
        answer,
        allow,
        permission,
        asked,
        ts,
    } = content;

    // the question as the agent's message, the answer as the owner's
    close(drawn, cur);
    gap(drawn);
    let border = open_answer_box(drawn, cur, width, colors, agent, permission, asked);
    let bar = [Span::styled("  ", border)];

    drawn.rows.extend(markdown::plain(question, inner, theme::bold(), &bar));

    if !allow {
        let refusal = if permission { "denied" } else { "declined" };

        drawn.rows.push(Row::plain(Line::from(bar.to_vec())));
        drawn
            .rows
            .extend(markdown::plain(refusal, inner, theme::fg(theme::pal().caution()), &bar));
    }

    close(drawn, cur);

    if allow {
        let answer = if permission && answer.is_empty() {
            "allow"
        } else {
            answer
        };

        gap(drawn);
        owner_bubble(drawn, width, answer, "", ts);
    }
}

pub(super) fn draw_agent_bubble(
    mut context: BubbleAgentContext<'_>,
    close: impl Fn(&mut Drawn, &mut Option<Open>),
    gap: impl Fn(&mut Drawn),
    item: &Item,
    agent: &str,
    ts: u64,
) {
    let run = matches!(item, Item::Run(_));
    let border = prepare_agent_bubble(&mut context, &close, &gap, (agent, run), ts);

    draw_agent_content(&mut context, item, agent, border);
}

pub(super) fn draw_message(context: BubbleTextContext<'_>, agent: &str, text: &str, thoughts: &[String], key: usize) {
    let BubbleTextContext {
        roster,
        fold,
        inner,
        drawn,
        bar,
    } = context;

    // the thoughts before the message: a folded line on its top
    thought_rows(drawn, thoughts, key, fold, inner, bar);

    if !text.trim().is_empty() {
        drawn.rows.extend(memo::markdown(text, inner, bar));
    }

    let asks = super::super::metadata::needs_harness_rows(text, agent, roster, inner, &bar[..1]);

    if !asks.is_empty() {
        drawn.rows.push(Row::plain(Line::from(bar.to_vec())));
        drawn.rows.extend(asks);
    }
}
#[derive(Clone, Copy)]
pub(super) struct BubbleAnswerContent<'render> {
    pub(super) agent: &'render str,
    pub(super) question: &'render str,
    pub(super) answer: &'render str,
    pub(super) allow: bool,
    pub(super) permission: bool,
    pub(super) asked: u64,
    pub(super) ts: u64,
}

pub(super) struct BubbleAnswerLayout<'render> {
    pub(super) colors: &'render HashMap<String, Color>,
    pub(super) width: usize,
    pub(super) inner: usize,
    pub(super) drawn: &'render mut Drawn,
    pub(super) cur: &'render mut Option<Open>,
}

pub(super) struct BubbleAgentContext<'render> {
    pub(super) thread: &'render Thread,
    pub(super) colors: &'render HashMap<String, Color>,
    pub(super) roster: &'render [(String, String)],
    pub(super) fold: &'render Fold<'render>,
    pub(super) width: usize,
    pub(super) inner: usize,
    pub(super) drawn: &'render mut Drawn,
    pub(super) cur: &'render mut Option<Open>,
    pub(super) last_of: &'render HashMap<&'render str, usize>,
    pub(super) idx: usize,
}

pub(super) struct BubbleTextContext<'render> {
    pub(super) roster: &'render [(String, String)],
    pub(super) fold: &'render Fold<'render>,
    pub(super) inner: usize,
    pub(super) drawn: &'render mut Drawn,
    pub(super) bar: &'render [Span<'static>; 1],
}

/// The style of AGENT's box: its bg and rules in the agent's color.
pub(super) fn agent_border(colors: &HashMap<String, Color>, agent: &str) -> Style {
    box_style(color_of(colors, agent))
}

fn prepare_agent_bubble(
    context: &mut BubbleAgentContext<'_>,
    close: &impl Fn(&mut Drawn, &mut Option<Open>),
    gap: &impl Fn(&mut Drawn),
    (agent, run): (&str, bool),
    ts: u64,
) -> Style {
    let color = color_of(context.colors, agent);
    let border = agent_border(context.colors, agent);
    let bar = [Span::styled("  ", border)];

    if context.cur.as_ref().and_then(|open| open.agent.as_deref()) != Some(agent) {
        close(context.drawn, context.cur);
        gap(context.drawn);

        let busy = at_work_to_the_end(context, agent);
        let mut name = vec![Span::styled(
            agent.to_owned(),
            Style::default().fg(color).add_modifier(Modifier::BOLD),
        )];

        // its harness and model: `claude/opus`
        if let Some((_, harness)) = context.roster.iter().find(|(name, _)| name == agent) {
            name.push(Span::raw("  "));
            name.push(Span::styled(harness.clone(), theme::muted()));
        }

        // the box's time: its 1st item's (a later minute: a divider with its time)
        let top = head_row(context.width, border, Vec::new(), &clock(ts));

        *context.cur = Some(Open {
            start: context.drawn.rows.len(),
            border,
            agent: Some(agent.to_owned()),
            minute: clock(ts),
            name,
            wave: busy.then_some(color),
        });
        context.drawn.rows.push(top);
    } else if run && sections::follows_run(context.thread, context.fold, context.idx) {
        // the rows of 1 stretch of work: 0 between
    } else if let Some(open) = context.cur.as_mut()
        && !run
        && open.minute != clock(ts)
    {
        // a new minute in the same box: blank, `──── 13:42`, blank (the item's own)
        open.minute = clock(ts);
        context.drawn.rows.push(Row::plain(Line::from(bar.to_vec())));
        context
            .drawn
            .rows
            .push(minute_divider(context.width, border, &open.minute));
        context.drawn.rows.push(Row::plain(Line::from(bar.to_vec())));
    } else {
        // the next item of the box: 1 blank row between (0 below the top border)
        context.drawn.rows.push(Row::plain(Line::from(bar.to_vec())));
    }

    border
}

/// AGENT works and every item from this one on is its own: its box gets the wave.
fn at_work_to_the_end(context: &BubbleAgentContext<'_>, agent: &str) -> bool {
    let own = |(i, item): (usize, &Item)| match item {
        Item::Run(run) if sections::is_silent(context.thread, context.fold, context.idx + i, run) => true,
        Item::Text { agent: owner, .. } | Item::Run(Run { agent: owner, .. }) | Item::Sub { agent: owner, .. } => {
            owner == agent
        }
        _ => false,
    };

    context.thread.working(agent)
        && context.last_of.get(agent).is_some_and(|&last| {
            last >= context.idx && context.thread.items[context.idx..=last].iter().enumerate().all(own)
        })
}

fn draw_agent_content(context: &mut BubbleAgentContext<'_>, item: &Item, agent: &str, border: Style) {
    let bar = [Span::styled("  ", border)];
    let site = sections::Site {
        thread: context.thread,
        fold: context.fold,
        item: context.idx,
        width: context.inner,
        margin: bar.to_vec(),
    };

    match item {
        Item::Text {
            text, thoughts, key, ..
        } => {
            draw_message(
                BubbleTextContext {
                    roster: context.roster,
                    fold: context.fold,
                    inner: context.inner,
                    drawn: context.drawn,
                    bar: &bar,
                },
                agent,
                text,
                thoughts,
                *key,
            );
        }
        Item::Run(run) => sections::draw(&site, context.drawn, run),
        Item::Sub { sub, key, .. } => sections::draw_sub(&site, context.drawn, *sub, *key),
        _ => {}
    }
}

fn open_answer_box(
    drawn: &mut Drawn,
    cur: &mut Option<Open>,
    width: usize,
    colors: &HashMap<String, Color>,
    agent: &str,
    permission: bool,
    asked: u64,
) -> Style {
    let color = color_of(colors, agent);
    let border = box_style(color);
    let what = if permission { " asked to run" } else { " asked" };
    let name = vec![
        Span::styled(
            agent.to_owned(),
            Style::default().fg(color).add_modifier(Modifier::BOLD),
        ),
        Span::styled(what, theme::muted()),
    ];

    let top = head_row(width, border, Vec::new(), &clock(asked));

    *cur = Some(Open {
        start: drawn.rows.len(),
        border,
        agent: None,
        minute: String::new(),
        name,
        wave: None,
    });
    drawn.rows.push(top);

    border
}
