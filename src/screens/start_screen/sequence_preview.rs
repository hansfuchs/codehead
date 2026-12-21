use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Clear, Paragraph};
use unicode_width::UnicodeWidthStr;

use crate::engine::sequences::{self, Resolved, Sequence};
use crate::features::sequences::sequence_rail::{self, Arc, Row};
use crate::ui::{dropdown, theme};

pub(super) struct SequenceMenuDraw {
    pub(super) bounds: Rect,
    pub(super) list_area: Rect,
    pub(super) list_rows: Vec<(Rect, usize)>,
    pub(super) cursor: usize,
    pub(super) selected_sequence: usize,
    pub(super) selected_step: usize,
    pub(super) steps: Option<(usize, usize)>,
}

pub(super) struct SequencePreview {
    sequence: Sequence,
    rows: Vec<Row>,
    arcs: Vec<Arc>,
    head: Line<'static>,
    labels_width: usize,
}

impl SequencePreview {
    pub(super) fn new(sequence: Sequence, library: &sequences::Library) -> Self {
        let nodes = sequences::resolve(&sequence, library);
        let rows = crate::features::sequences::rail_rows(&nodes);
        let arcs = sequence_rail::arcs(&nodes, |_| 0);
        let head = crate::features::sequences::head_line(&sequence, &nodes);
        let labels_width = labels_width(&nodes);

        Self {
            sequence,
            rows,
            arcs,
            head,
            labels_width,
        }
    }

    pub(super) fn place(&self, menu: &SequenceMenuDraw) -> Option<Rect> {
        let want =
            (self.head.width().max(self.sequence.description.width()).max(
                titles_width(&self.rows) + 8 + usize::from(sequence_rail::arcs_width(&self.arcs)) + self.labels_width,
            ) + 4) as u16;
        let row_y = menu
            .list_rows
            .iter()
            .find(|(_, index)| *index == menu.cursor)
            .map_or(menu.list_area.y + 1, |(area, _)| area.y);
        let right = menu.bounds.right().saturating_sub(menu.list_area.right());

        let width = if right >= 50 {
            want.clamp(40, right)
        } else {
            want.max(40)
        };

        let beside = dropdown::place_beside_max(
            menu.list_area,
            row_y,
            width,
            self.rows.len() + 3,
            40,
            menu.bounds,
            menu.list_area,
        );

        // 0 room beside the sequences: the steps (with the keys) take their place, the preview goes
        beside.or_else(|| {
            menu.steps
                .map(|_| dropdown::in_place_of(menu.list_area, width, menu.bounds))
        })
    }

    pub(super) fn draw(self, frame: &mut Frame, area: Rect, menu: &SequenceMenuDraw) -> (Vec<(Rect, usize)>, usize) {
        let inner = preview_frame(frame, area, menu.steps.is_some());

        frame.render_widget(
            Paragraph::new(self.head),
            Rect {
                height: 1.min(inner.height),
                ..inner
            },
        );

        let description = crate::ui::text_wrap::rows_max(&self.sequence.description, usize::from(inner.width), 2);
        let description_h = (description.len() as u16).min(inner.height.saturating_sub(1));

        frame.render_widget(
            Paragraph::new(
                description
                    .into_iter()
                    .map(|row| Line::styled(row, theme::muted()))
                    .collect::<Vec<_>>(),
            ),
            Rect {
                y: inner.y + 1.min(inner.height),
                height: description_h,
                ..inner
            },
        );

        let top = 2 + description_h.max(1);
        let rail = Rect {
            y: inner.y + top.min(inner.height),
            height: inner.height.saturating_sub(top),
            ..inner
        };

        let cursor = match menu.steps {
            Some((step, _)) => Some(step),
            None => (menu.cursor == menu.selected_sequence).then_some(menu.selected_step),
        };

        let offset = menu.steps.map_or(0, |(step, offset)| {
            dropdown::fit(offset, step, self.rows.len(), usize::from(rail.height))
        });

        let rows = sequence_rail::draw(
            frame.buffer_mut(),
            rail,
            &self.rows,
            &self.arcs,
            cursor,
            menu.steps.is_some(),
            offset,
        );

        (rows, offset)
    }
}

fn preview_frame(frame: &mut Frame, area: Rect, active: bool) -> Rect {
    frame.render_widget(Clear, area);

    let note = if active {
        " ↑↓: start · enter: pick · ←: back "
    } else {
        " → start step · enter: from step 1 "
    };

    let block = Block::default()
        .borders(Borders::ALL)
        .border_style(if active { theme::accent() } else { theme::line() })
        .title(Span::styled(" preview ", theme::muted()))
        .title_bottom(theme::frame_hints(note, area.width));
    let inner = block.inner(area);

    frame.render_widget(block, area);

    Rect {
        x: inner.x + 1,
        width: inner.width.saturating_sub(2),
        ..inner
    }
}

fn titles_width(rows: &[Row]) -> usize {
    rows.iter()
        .map(|row| row.title.width() + row.tags.iter().map(|(title, _)| title.width() + 2).sum::<usize>())
        .max()
        .unwrap_or(0)
}

fn labels_width(nodes: &[Resolved]) -> usize {
    nodes
        .iter()
        .flat_map(|node| node.edges.iter().map(|(key, _)| key.width() + 4))
        .chain(
            nodes
                .iter()
                .map(|node| node.loops.as_ref().map_or(0, |label| label.1.width() + 14)),
        )
        .max()
        .unwrap_or(0)
}
