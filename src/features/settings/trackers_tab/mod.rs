//! The trackers sub-tab: the repo's `.codehead/tracker.toml` and the Linear API key (keychain only, masked here).

use std::path::{Path, PathBuf};

use ratatui::layout::Rect;

use crate::infra::trackers::{Config, Kind, States};
use crate::ui::textarea::TextArea;

mod draw;
mod key;
mod save;

#[cfg(test)]
#[path = "settings_trackers_tab_tests.rs"]
mod tests;

/// A row of the tab. The rows shown depend on the kind (`rows`).
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Row {
    Kind,
    Status,
    Team,
    Started,
    Review,
    Done,
    Key,
}

/// The kind row cycles through these: None = 0 tracker (the file goes).
const KINDS: [Option<Kind>; 4] = [None, Some(Kind::Github), Some(Kind::Gitlab), Some(Kind::Linear)];

pub(crate) struct TrackersTab {
    repo: Option<PathBuf>,
    kind: Option<Kind>,
    status: bool,
    /// Team, started, review, done.
    texts: [TextArea; 4],
    /// The file's text when the kind went to none: the next kind writes over it, the owner's other keys stay.
    removed: String,
    /// The Linear key as typed: masked on screen, into the keychain on enter.
    secret: String,
    /// The key is in the keychain or `$LINEAR_API_KEY`. None: not checked (0 Linear).
    has_key: Option<bool>,
    cursor: usize,
    editing: bool,
    /// The edited field's text at entry: esc puts it back.
    entry: String,
    note: String,
    error: bool,
    /// Click targets of the last draw: (area, row index).
    hits: Vec<(Rect, usize)>,
}

impl TrackersTab {
    pub(crate) fn new() -> Self {
        Self {
            repo: None,
            kind: None,
            status: true,
            texts: texts(None, ["", "", "", ""]),
            removed: String::new(),
            secret: String::new(),
            has_key: None,
            cursor: 0,
            editing: false,
            entry: String::new(),
            note: String::new(),
            error: false,
            hits: Vec::new(),
        }
    }

    /// The repo of the task screen: another repo → its file read again.
    pub(crate) fn set_repo(&mut self, repo: Option<&Path>) {
        if self.repo.as_deref() == repo {
            return;
        }

        self.repo = repo.map(Path::to_path_buf);
        self.load();
    }

    /// An esc leaves an open field here.
    pub(crate) fn holds_esc(&self) -> bool {
        self.editing
    }

    /// The file as it is now (another thread may have written it).
    pub(crate) fn enter(&mut self) {
        self.load();
    }

    fn load(&mut self) {
        let config = self.repo.as_deref().and_then(Config::load);
        let kind = config.as_ref().map(|config| config.kind);
        let team = config.as_ref().map_or_default(|config| config.team.clone());
        let states = config.as_ref().and_then(|config| config.states.clone());
        let names = states.map_or_else(
            || ["", "", ""].map(String::from),
            |states| [states.started, states.review, states.done],
        );

        self.kind = kind;
        self.status = config.as_ref().is_none_or(|config| config.status);
        self.texts = texts(kind, [&team, &names[0], &names[1], &names[2]]);
        self.editing = false;
        self.secret.clear();
        self.cursor = self.cursor.min(self.rows().len() - 1);
        self.check_key();

        self.note = match &self.repo {
            Some(repo) if config.is_none() && crate::infra::trackers::configured(repo) => {
                self.error = true;
                "tracker.toml does not parse: a save writes it again".into()
            }
            _ => {
                self.error = false;
                "changes apply on enter".into()
            }
        };
    }

    /// The rows the kind has: 0 tracker → the kind row only.
    pub(crate) fn rows(&self) -> Vec<Row> {
        match self.kind {
            None => vec![Row::Kind],
            Some(Kind::Linear) => vec![
                Row::Kind,
                Row::Status,
                Row::Team,
                Row::Started,
                Row::Review,
                Row::Done,
                Row::Key,
            ],
            Some(Kind::Github | Kind::Gitlab) => vec![Row::Kind, Row::Status, Row::Started, Row::Review, Row::Done],
        }
    }

    fn check_key(&mut self) {
        self.has_key = (self.kind == Some(Kind::Linear)).then(crate::infra::trackers::linear_key_stored);
    }

    pub(crate) fn paste(&mut self, text: &str) {
        if !self.editing {
            return;
        }

        let text = text.replace(['\n', '\r'], "");

        match self.rows().get(self.cursor).copied().and_then(text_index) {
            Some(i) => self.texts[i].insert(&text),
            None => self.secret.push_str(text.trim()),
        }
    }

    /// Keys of the help bar.
    pub(crate) fn help(&self) -> &'static [(&'static str, &'static str)] {
        if self.editing {
            return &[("enter", "save"), ("esc", "undo edit")];
        }

        &[("↑↓", "move"), ("enter", "change / edit"), ("←→", "kind / status")]
    }

    pub(crate) fn row_at(&self, at: ratatui::layout::Position) -> Option<Rect> {
        self.hits
            .iter()
            .find(|(rect, _)| rect.contains(at))
            .map(|(rect, _)| *rect)
    }
}

/// The text field of ROW: index into `texts`. None: 0 text field (kind, status, key).
fn text_index(row: Row) -> Option<usize> {
    match row {
        Row::Team => Some(0),
        Row::Started => Some(1),
        Row::Review => Some(2),
        Row::Done => Some(3),
        Row::Kind | Row::Status | Row::Key => None,
    }
}

/// The 4 text fields with VALUES, their placeholders KIND's defaults.
fn texts(kind: Option<Kind>, values: [&str; 4]) -> [TextArea; 4] {
    let defaults = kind.map_or_else(|| States::of(Kind::Github), States::of);

    let label = |default: &str| {
        if default.is_empty() {
            "0 label".to_string()
        } else {
            format!("default: {default}")
        }
    };

    let hints = [
        "the key's own issues (or a team key: ENG)".to_string(),
        label(&defaults.started),
        label(&defaults.review),
        label(&defaults.done),
    ];

    [0, 1, 2, 3].map(|i| {
        let mut input = TextArea::new(true, &hints[i]);

        input.set_text(values[i]);
        input.move_end();
        input
    })
}
