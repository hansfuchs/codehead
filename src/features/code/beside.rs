use ratatui::layout::Rect;

/// The column on a wide screen, on a narrower one, the screen it needs.
const WIDE: (u16, u16) = (46, 120);
const NARROW: (u16, u16) = (38, 100);
pub(crate) const SHEET_ROWS: u16 = 17;

/// AREA as the editor's part and the part of what opens beside it (the new-thread form, a thread's
/// chat): a column at its right, a sheet under it on a narrow SCREEN (columns).
pub(crate) fn beside(area: Rect, screen: u16) -> (Rect, Rect) {
    let column = [WIDE, NARROW]
        .into_iter()
        .find(|(_, needed)| screen >= *needed)
        .map(|(width, _)| width);

    let (editor_width, editor_height) = match column {
        Some(width) => (area.width - width, area.height),
        None => (area.width, area.height - SHEET_ROWS.min(area.height / 2)),
    };

    let editor = Rect {
        width: editor_width,
        height: editor_height,
        ..area
    };

    let form = if column.is_some() {
        Rect {
            x: editor.right(),
            width: area.width - editor_width,
            ..area
        }
    } else {
        Rect {
            y: editor.bottom(),
            height: area.height - editor_height,
            ..area
        }
    };

    (editor, form)
}
