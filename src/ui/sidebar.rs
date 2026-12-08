//! The sidebar of a view (the chat's threads + agents, the merge tab's PR list, the files
//! list): 1 width for all of them, so the content right of it starts at the same column.

/// Columns of a sidebar at most (the empty column right of it not incl.).
pub(crate) const WIDTH: u16 = 60;
