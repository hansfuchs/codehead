use super::{Frame, Pick, Rect, TextArea, UnicodeWidthStr, box_size, dropdown, text_box};

impl Pick {
    /// The dropdown for the `#` of TA (TA rendered this frame) inside BOUNDS: below the `#`, 0 room
    /// there: above or below AVOID (the prompt box), and the box with the current (hovered) shortcut's text beside it.
    pub(crate) fn render(&mut self, frame: &mut Frame, input: &TextArea, bounds: Rect, avoid: Rect) {
        self.hide();
        let Some(open) = self.open(input) else { return };
        let Some(pos) = input.screen_pos(open.at) else { return };
        let (above, room, anchor) = dropdown::beside(bounds, avoid, pos, 5);
        let count = open.matches.len();
        let width = (open
            .matches
            .iter()
            .map(|&i| open.list[i].name.width())
            .max()
            .unwrap_or(0)
            + 6)
        .clamp(20, 40) as u16;

        let Some(area) = dropdown::place(anchor, width, count, room, above) else {
            return;
        };

        let rows = shortcut_rows(&open);

        self.draw_preview(
            frame,
            &(open),
            &(rows),
            ShortcutLayout {
                bounds,
                count,
                room,
                area,
            },
        );
    }

    fn draw_preview(
        &mut self,
        frame: &mut Frame<'_>,
        open: &super::Open,
        rows: &Vec<dropdown::Row>,
        settings: ShortcutLayout,
    ) {
        let ShortcutLayout {
            bounds,
            count,
            room,
            area,
        } = settings;

        let (off, hits) = dropdown::list(
            frame,
            area,
            dropdown::List {
                label: "shortcuts",
                note: "enter",
                rows,
                cursor: self.cursor,
                offset: self.offset,
                empty: "0 shortcuts",
            },
        );

        self.offset = off;
        self.rows = hits;
        self.area = area;

        // the 2nd box: the text of the hovered row, else of the current one
        let cur = self.hover.filter(|&hovered| hovered < count).unwrap_or(self.cursor);
        let shortcut = &open.list[open.matches[cur]];
        let (bw, br) = box_size(&shortcut.text, bounds);
        let row_y = self
            .rows
            .iter()
            .find(|(_, i)| *i == cur)
            .map_or(area.y + 1, |(rect, _)| rect.y);

        if let Some(row) = dropdown::place_beside(area, row_y, bw, br, room, area) {
            text_box(frame, row, &format!("#{}", shortcut.name), &shortcut.text);
        }
    }
}

#[derive(Clone, Copy)]
struct ShortcutLayout {
    bounds: Rect,
    count: usize,
    room: Rect,
    area: Rect,
}

fn shortcut_rows(open: &super::Open) -> Vec<dropdown::Row> {
    open.matches
        .iter()
        .map(|&i| dropdown::Row {
            text: format!("#{}", open.list[i].name),
            detail: String::new(),
            now: false,
            marks: Vec::new(),
        })
        .collect()
}
