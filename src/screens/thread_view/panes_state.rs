use super::{Pane, Path, PathBuf};

pub(super) struct PaneState {
    pub(super) pane: Pane,
    pub(super) changes: crate::features::changes::View,
    /// The changes views of the thread's other checkouts: a typed message, a running git step stay with theirs.
    pub(super) parked: std::collections::HashMap<PathBuf, crate::features::changes::View>,
    pub(super) files: crate::features::files::View,
    /// yazi on this path: the view loop runs it full screen (codehead suspends).
    pub(super) yazi: Option<PathBuf>,
    /// A program to run full screen (a terminal editor): the view loop runs it.
    pub(super) outside: Option<Vec<std::ffi::OsString>>,
    pub(super) prompt_focus: bool,
    pub(super) code: super::code_tab::CodeTab,
}

impl PaneState {
    pub(super) fn new(id: &str, cwd: &Path) -> Self {
        Self {
            // never the code tab: its editor would take codehead's keys
            pane: Pane::Chat,
            changes: crate::features::changes::View::new(id, cwd),
            parked: std::collections::HashMap::new(),
            files: crate::features::files::View::new(id, cwd),
            yazi: None,
            outside: None,
            prompt_focus: false,
            code: super::code_tab::CodeTab::new(id, cwd),
        }
    }
}
