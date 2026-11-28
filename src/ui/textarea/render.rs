use super::{
    Frame, Line, Modifier, Paragraph, Pos, Position, Rect, Span, TextArea, fence_colors, list_item, mention_colors,
    theme,
};

impl TextArea {
    pub(crate) fn render(&mut self, frame: &mut Frame, area: Rect, focused: bool) {
        self.area = area;
        self.vis.clear();
        self.layout();
        let width = area.width.saturating_sub(1) as usize;
        let height = area.height as usize;
        let (crow, cx) = self.visual_of(self.cur);

        if self.follow {
            self.follow_cursor(height, crow);
        }

        self.scroll = self.scroll.min(self.vis.len().saturating_sub(1));
        let base = self.style.unwrap_or_else(theme::panel);

        frame.render_widget(Paragraph::new("").style(base), area);

        if self.is_empty() && !self.placeholder.is_empty() {
            frame.render_widget(
                Paragraph::new(self.placeholder.as_str()).style(base.fg(theme::pal().subtext0)),
                area,
            );
        } else {
            draw_text_rows(frame, area, height, base, self);
        }

        if focused && crow >= self.scroll && crow < self.scroll + height {
            frame.set_cursor_position(Position {
                x: area.x + cx.min(width) as u16,
                y: area.y + (crow - self.scroll) as u16,
            });
        }
    }

    fn follow_cursor(&mut self, height: usize, crow: usize) {
        if crow < self.scroll {
            self.scroll = crow;
        } else if crow >= self.scroll + height {
            self.scroll = crow + 1 - height;
        }
    }
}

fn draw_text_rows(
    frame: &mut Frame<'_>,
    area: Rect,
    height: usize,
    base: ratatui::prelude::Style,
    input: &mut TextArea,
) {
    let sel = input.range();
    let sel_style = theme::pill();
    let mut lines = Vec::new();

    let (code, fence) = if input.single {
        (Vec::new(), Vec::new())
    } else {
        fence_colors(&input.lines)
    };

    for seg in input.vis.iter().skip(input.scroll).take(height) {
        draw_text_row(
            input,
            &mut lines,
            seg,
            TextRowStyles {
                base,
                sel,
                sel_style,
                code: &code,
                fence: &fence,
            },
        );
    }

    frame.render_widget(Paragraph::new(lines).style(base), area);
}

fn draw_text_row(input: &TextArea, lines: &mut Vec<Line<'_>>, seg: &super::Seg, settings: TextRowStyles<'_>) {
    let TextRowStyles {
        base,
        sel,
        sel_style,
        code,
        fence,
    } = settings;

    let line = &input.lines[seg.row];
    let colors = mention_colors(line, &input.marks);
    let code_row = code.get(seg.row).and_then(|row_colors| row_colors.as_ref());
    let fence_row = fence.get(seg.row).copied().unwrap_or(false);

    // `- ` / `* ` / `+ ` items outside code show as `•` (the text keeps the marker)
    let bullet = (code_row.is_none() && !fence_row && !input.single)
        .then(|| bullet_column(line))
        .flatten();

    let mut spans: Vec<Span> = Vec::new();
    let (mut buf, mut buf_style) = (String::new(), base);

    for (col, &ch) in line.iter().enumerate().take(seg.end).skip(seg.start) {
        let pos = Pos { row: seg.row, col };

        let style = if sel.is_some_and(|(start, end)| pos >= start && pos < end) {
            sel_style
        } else if let Some(color) = colors[col] {
            base.fg(color).add_modifier(Modifier::BOLD)
        } else if let Some(color) = code_row.and_then(|row_colors| row_colors.get(col)) {
            base.fg(*color)
        } else if fence_row {
            base.fg(theme::pal().subtext0)
        } else {
            base
        };

        if style != buf_style && !buf.is_empty() {
            spans.push(Span::styled(std::mem::take(&mut buf), buf_style));
        }

        buf_style = style;
        buf.push(if bullet == Some(col) { '•' } else { ch });
    }

    // a selected line break shows as 1 selected cell
    let nl_selected = seg.last
        && sel.is_some_and(|(start, end)| {
            Pos {
                row: seg.row,
                col: seg.end,
            } >= start
                && Pos {
                    row: seg.row,
                    col: seg.end,
                } < end
        });

    if !buf.is_empty() {
        spans.push(Span::styled(buf, buf_style));
    }

    if nl_selected {
        spans.push(Span::styled(" ", sel_style));
    }

    lines.push(Line::from(spans));
}

fn bullet_column(line: &[char]) -> Option<usize> {
    list_item(line)
        .filter(|(_, width, _)| {
            *width <= 6
                && matches!(
                    line.get(line.iter().take_while(|ch| **ch == ' ').count()),
                    Some('-' | '*' | '+')
                )
        })
        .map(|(indent, _, _)| indent)
}

#[derive(Clone, Copy)]
struct TextRowStyles<'context> {
    base: ratatui::prelude::Style,
    sel: Option<(Pos, Pos)>,
    sel_style: ratatui::prelude::Style,
    code: &'context [Option<Vec<ratatui::prelude::Color>>],
    fence: &'context [bool],
}

#[cfg(test)]
impl TextArea {
    /// 1 draw at WIDTH x 5 (tests: what a frame sets, the wrap, the scroll).
    pub(super) fn render_for_test(&mut self, width: u16) {
        let backend = ratatui::backend::TestBackend::new(width, 5);
        let mut term = ratatui::Terminal::new(backend).unwrap();

        term.draw(|frame| self.render(frame, ratatui::layout::Rect::new(0, 0, width, 5), false))
            .unwrap();
    }
}
