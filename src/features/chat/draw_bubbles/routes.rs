use super::{
    BubbleAgentContext, BubbleAnswerContent, BubbleAnswerLayout, BubbleRenderContext, Drawn, House, Item, Message,
    Modifier, Open, Run, Span, Style, box_style, clock, color_of, draw_agent_bubble, draw_settled_bubble, guard_rows,
    head_row, kid_rows, kid_tag, sections, shell_rows,
};

pub(super) fn render_bubble_settled(
    context: &BubbleRenderContext<'_>,
    drawn: &mut Drawn,
    cur: &mut Option<Open>,
    close: &impl Fn(&mut Drawn, &mut Option<Open>),
    gap: &impl Fn(&mut Drawn),
    _idx: usize,
    item: &Item,
) {
    let Item::Settled {
        agent,
        question,
        answer,
        allow,
        permission,
        asked,
        ts,
    } = item
    else {
        return;
    };

    draw_settled_bubble(
        BubbleAnswerLayout {
            colors: context.colors,
            width: context.width,
            inner: context.inner,
            drawn,
            cur,
        },
        close,
        gap,
        BubbleAnswerContent {
            agent,
            question,
            answer,
            allow: *allow,
            permission: *permission,
            asked: *asked,
            ts: *ts,
        },
    );
}
/// A message between agents: the row of a section, in 0 box.
pub(super) fn draw_message_row(context: &BubbleRenderContext<'_>, drawn: &mut Drawn, idx: usize, message: &Message) {
    let color = color_of(context.colors, &message.from);
    let site = sections::Site {
        thread: context.thread,
        fold: context.fold,
        item: idx,
        width: context.inner,
        margin: vec![Span::raw("  ")],
    };

    sections::draw_message(&site, drawn, message, color);
}

/// codehead's checks after a turn: under the band, in 0 box.
pub(super) fn draw_house_row(context: &BubbleRenderContext<'_>, drawn: &mut Drawn, idx: usize, house: &House) {
    let site = sections::Site {
        thread: context.thread,
        fold: context.fold,
        item: idx,
        width: context.inner,
        margin: vec![Span::raw("  ")],
    };

    sections::draw_house(&site, drawn, house);
}
pub(super) fn render_bubble_text_run_sub(
    context: &BubbleRenderContext<'_>,
    drawn: &mut Drawn,
    cur: &mut Option<Open>,
    close: &impl Fn(&mut Drawn, &mut Option<Open>),
    gap: &impl Fn(&mut Drawn),
    idx: usize,
    item: &Item,
) {
    let (Item::Text { agent, ts, .. } | Item::Run(Run { agent, start: ts, .. }) | Item::Sub { agent, ts, .. }) = item
    else {
        return;
    };

    draw_agent_bubble(
        BubbleAgentContext {
            thread: context.thread,
            colors: context.colors,
            roster: context.roster,
            fold: context.fold,
            width: context.width,
            inner: context.inner,
            drawn,
            cur,
            last_of: context.last_of,
            idx,
        },
        close,
        gap,
        item,
        agent,
        *ts,
    );
}
pub(super) fn render_bubble_kid(
    context: &BubbleRenderContext<'_>,
    drawn: &mut Drawn,
    cur: &mut Option<Open>,
    close: &impl Fn(&mut Drawn, &mut Option<Open>),
    gap: &impl Fn(&mut Drawn),
    _idx: usize,
    item: &Item,
) {
    let Item::Kid {
        agent,
        title,
        state,
        text,
        ts,
    } = item
    else {
        return;
    };

    // a box of its own (0 merge with the agent's own messages)
    close(drawn, cur);
    gap(drawn);
    let color = color_of(context.colors, agent);
    let border = box_style(color);
    let mut name = vec![Span::styled(
        agent.clone(),
        Style::default().fg(color).add_modifier(Modifier::BOLD),
    )];

    name.extend(kid_tag(agent, state));
    let top = head_row(context.width, border, Vec::new(), &clock(*ts));

    *cur = Some(Open {
        start: drawn.rows.len(),
        border,
        agent: None,
        minute: String::new(),
        name,
        wave: None,
    });
    drawn.rows.push(top);
    let bar = [Span::styled("  ", border)];

    drawn.rows.extend(kid_rows(title, state, text, context.inner, &bar));
    close(drawn, cur);
}
pub(super) fn render_bubble_shell(
    context: &BubbleRenderContext<'_>,
    drawn: &mut Drawn,
    cur: &mut Option<Open>,
    close: &impl Fn(&mut Drawn, &mut Option<Open>),
    gap: &impl Fn(&mut Drawn),
    _idx: usize,
    item: &Item,
) {
    let Item::Shell {
        command,
        output,
        code,
        ts,
        dir,
    } = item
    else {
        return;
    };

    close(drawn, cur);
    gap(drawn);
    drawn
        .rows
        .extend(shell_rows(command, output, *code, *ts, dir.as_deref(), context.width));
}
pub(super) fn render_bubble_guard(
    context: &BubbleRenderContext<'_>,
    drawn: &mut Drawn,
    cur: &mut Option<Open>,
    close: &impl Fn(&mut Drawn, &mut Option<Open>),
    gap: &impl Fn(&mut Drawn),
    _idx: usize,
    item: &Item,
) {
    let Item::Guard { agent, refs, later } = item else {
        return;
    };

    close(drawn, cur);
    gap(drawn);
    drawn.rows.extend(guard_rows(agent, refs, later, context.width));
}
