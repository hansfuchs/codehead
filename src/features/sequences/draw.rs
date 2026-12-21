use super::{Focus, Frame, Line, Modifier, Paragraph, Rect, SequencesTab, Span, Style, Sub, UnicodeWidthStr, theme};
use crate::ui::filter_row;

impl SequencesTab {
    pub(crate) fn draw(&mut self, frame: &mut Frame, area: Rect, active: bool) {
        draw_sequences_tab(self, frame, area, active);
    }

    fn draw_body(&mut self, frame: &mut Frame<'_>, area: Rect, active: bool) {
        let body = Rect {
            y: area.y + 3,
            height: area.height - 3,
            ..area
        };
        let list_w = (body.width / 3).clamp(24, 40);
        let list = Rect { width: list_w, ..body };

        self.hit_regions.list_rect = list;
        self.draw_list(frame, list, active);
        let right = Rect {
            x: list.right() + 2,
            width: body.width.saturating_sub(list_w + 2),
            ..body
        };

        match self.sub {
            Sub::Sequences => self.draw_sequence(frame, right, active),
            Sub::Steps => self.draw_step(frame, right, active),
        }

        if let Some(error) = self.error.clone() {
            crate::ui::text_wrap::draw_foot(frame, area, &error, Style::default().fg(theme::pal().error()), 3);
        }

        self.draw_ask(frame, right);
        self.draw_picker(frame, right, area);
    }
}

fn draw_sub_tab(
    area: Rect,
    active: bool,
    x: &mut u16,
    spans: &mut Vec<Span<'_>>,
    sub: Sub,
    label: &str,
    tab: &mut SequencesTab,
) {
    let on = sub == tab.sub;

    let style = if on {
        if active && tab.focus == Focus::List {
            theme::pill().add_modifier(Modifier::BOLD)
        } else {
            theme::panel().fg(theme::pal().accent).add_modifier(Modifier::BOLD)
        }
    } else {
        theme::muted()
    };

    let tab_width = label.width() as u16 + 2;

    tab.hit_regions.sub_rects.push((
        Rect {
            x: *x,
            y: area.y,
            width: tab_width,
            height: 1,
        },
        sub,
    ));
    *x += tab_width + 1;
    spans.push(Span::styled(format!(" {label} "), style));
    spans.push(Span::raw(" "));
}

fn draw_sequences_tab(state: &mut SequencesTab, frame: &mut Frame, area: Rect, active: bool) {
    state.hit_regions.rows.clear();
    state.hit_regions.rail_rows.clear();
    state.hit_regions.sub_rects.clear();
    state.hit_regions.filter = Rect::default();
    state.hit_regions.field_rects.clear();

    if area.height < 7 || area.width < 40 {
        frame.render_widget(Line::styled("needs 40 columns, 7 rows", theme::muted()), area);
        return;
    }

    let mut x = area.x;
    let mut spans = Vec::new();

    for (sub, label) in [(Sub::Sequences, "sequences"), (Sub::Steps, "steps")] {
        draw_sub_tab(area, active, &mut x, &mut spans, sub, label, state);
    }

    frame.render_widget(Paragraph::new(Line::from(spans)), Rect { height: 1, ..area });

    state.hit_regions.filter = Rect {
        y: area.y + 1,
        height: filter_row::HEIGHT,
        ..area
    };

    let (place, total) = match state.sub {
        Sub::Sequences => ("sequences", state.lib.sequences.len()),
        Sub::Steps => ("steps", state.lib.steps.len()),
    };

    let look = filter_row::Look {
        place,
        focused: state.filtering,
        matches: "name",
        count: &filter_row::count(&state.filter, state.list().len(), total),
        ..Default::default()
    };

    filter_row::draw_text(frame, state.hit_regions.filter, &state.filter, &look);

    state.draw_body(frame, area, active);
}
