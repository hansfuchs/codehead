use super::{
    AnswerContent, Color, Drawn, Item, Line, LineMessageContext, LineRenderContext, Row, Span, Style, TextContent,
    badge, color_of, draw_message_lines, draw_settled_line, kid_rows, kid_tag, shell_rows,
};

pub(super) fn render_line_text(
    context: &mut LineRenderContext<'_>,
    blank: &impl Fn(&mut Drawn),
    divider: &impl Fn(&mut Drawn, Color, &str),
    item: &Item,
) {
    let Item::Text {
        agent,
        text,
        ts,
        thoughts,
        key,
    } = item
    else {
        return;
    };

    draw_message_lines(
        LineMessageContext {
            colors: context.colors,
            roster: context.roster,
            fold: context.fold,
            width: context.width,
            drawn: context.drawn,
            last_agent: context.last_agent,
            minute: context.minute,
        },
        blank,
        divider,
        TextContent {
            agent,
            text,
            ts: *ts,
            thoughts,
            key: *key,
        },
    );
}
pub(super) fn render_line_kid(
    context: &mut LineRenderContext<'_>,
    blank: &impl Fn(&mut Drawn),
    _divider: &impl Fn(&mut Drawn, Color, &str),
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

    let color = color_of(context.colors, agent);

    blank(context.drawn);
    let mut head = badge(agent, color, *ts);

    head.splice(1..1, kid_tag(agent, state));
    context.drawn.rows.push(Row::plain(Line::from(head)));
    context.drawn.rows.extend(kid_rows(
        title,
        state,
        text,
        context.width,
        &[Span::styled("│ ", Style::default().fg(color))],
    ));
    *context.last_agent = None;
}
pub(super) fn render_line_shell(
    context: &mut LineRenderContext<'_>,
    blank: &impl Fn(&mut Drawn),
    _divider: &impl Fn(&mut Drawn, Color, &str),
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

    blank(context.drawn);
    context
        .drawn
        .rows
        .extend(shell_rows(command, output, *code, *ts, dir.as_deref(), context.width));
    *context.last_agent = None;
}
pub(super) fn render_line_settled(
    context: &mut LineRenderContext<'_>,
    _blank: &impl Fn(&mut Drawn),
    _divider: &impl Fn(&mut Drawn, Color, &str),
    item: &Item,
) {
    let Item::Settled {
        agent,
        question,
        answer,
        allow,
        permission,
        ..
    } = item
    else {
        return;
    };

    draw_settled_line(
        context.colors,
        context.width,
        context.drawn,
        context.last_agent,
        AnswerContent {
            agent,
            question,
            answer,
            allow: *allow,
            permission: *permission,
        },
    );
}
