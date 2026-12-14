//! The sidebar of a view (the chat's threads + agents, the merge tab's PR list, the files
//! list): 1 width for all of them, so the content right of it starts at the same column.

/// Columns of a sidebar at most (the empty column right of it not incl.).
pub(crate) const WIDTH: u16 = 60;
/// Columns of a sidebar at least: room for a thread card and the tokens box.
const MIN_WIDTH: u16 = 48;

/// Columns of a sidebar on a screen of SCREEN columns: the threads sidebar and the files list
/// take the same, on every tab.
pub(crate) fn width(screen: u16) -> u16 {
    (screen / 4).clamp(MIN_WIDTH, WIDTH)
}
