//! The rows of a space, on its page and in the new space form: 1 stop per value, 1 per item of a
//! list. The page writes each change; the form holds them until save.

use ratatui::layout::Rect;

use super::lines::{SubLine, sub_lines};
use crate::domain::spaces::{COLORS, Space};
use crate::ui::textarea::TextArea;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Row {
    Name,
    Color,
    Folders,
    User,
    Owners,
    SshKey,
    Email,
    Subscriptions,
    Agents,
    Home,
    Mcp,
    Sandbox,
    Save,
    Cancel,
}

/// The rows of a space's page.
pub(super) const PAGE_ROWS: [Row; 12] = [
    Row::Name,
    Row::Color,
    Row::Folders,
    Row::User,
    Row::Owners,
    Row::SshKey,
    Row::Email,
    Row::Subscriptions,
    Row::Agents,
    Row::Home,
    Row::Mcp,
    Row::Sandbox,
];

/// The rows of the new space form.
pub(super) const FORM_ROWS: [Row; 12] = [
    Row::Name,
    Row::Color,
    Row::Folders,
    Row::User,
    Row::Owners,
    Row::SshKey,
    Row::Email,
    Row::Subscriptions,
    Row::Home,
    Row::Sandbox,
    Row::Save,
    Row::Cancel,
];

/// A place the focus can be: ROW, and ITEM of it (a folder, a subscription, an add button).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) struct Stop {
    pub(super) row: Row,
    pub(super) item: usize,
}

/// What a key asks of the page or form that holds the rows.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(super) enum Step {
    Stay,
    /// The space changed: the page writes it.
    Changed,
    /// A browser sign-in of a new subscription of the provider.
    SignIn(&'static str),
    /// The sign-in of subscription KEY again.
    Renew(String),
    /// ↑ from the 1st row.
    Up,
    Back,
    Save,
    Cancel,
}

/// The last row: what came of the last change.
#[derive(Clone, Default, PartialEq, Eq, Debug)]
pub(super) struct Note {
    pub(super) text: String,
    pub(super) error: bool,
}

pub(super) struct Editor {
    pub(super) space: Space,
    pub(super) rows: &'static [Row],
    pub(super) focus: usize,
    pub(super) input: Option<TextArea>,
    /// `d` once: the 2nd deletes.
    pub(super) armed: bool,
    pub(super) note: Note,
    /// The subscriptions as the page shows them: login, plan, state, usage.
    pub(super) subs: Vec<SubLine>,
    /// The subscriptions of this machine in 0 space: enter adds 1 to this space.
    pub(super) free: Vec<String>,
    /// The agents row: names that work in this space only, the count that works in any.
    pub(super) agents: (Vec<String>, usize),
    /// The sandbox row's value.
    pub(super) sandbox: String,
    /// Click targets of the last draw: (area, stop).
    pub(super) hits: Vec<(Rect, usize)>,
}

impl Editor {
    pub(super) fn new(space: Space, rows: &'static [Row], subs: Vec<SubLine>) -> Self {
        let tier = crate::infra::config::sandbox_tier();

        let sandbox = if tier == "off" {
            "off · every repo in reach".to_string()
        } else {
            "on · other spaces hidden".to_string()
        };

        Self {
            subs,
            free: Vec::new(),
            space,
            rows,
            focus: 0,
            input: None,
            armed: false,
            note: Note::default(),
            agents: (Vec::new(), 0),
            sandbox,
            hits: Vec::new(),
        }
    }

    /// Every stop, top to bottom.
    pub(super) fn stops(&self) -> Vec<Stop> {
        self.rows
            .iter()
            .flat_map(|&row| (0..self.items(row)).map(move |item| Stop { row, item }))
            .collect()
    }

    /// The stops of ROW: a list's items and its add buttons, else 1.
    pub(super) fn items(&self, row: Row) -> usize {
        match row {
            Row::Folders => self.space.roots.len() + 1,
            Row::Subscriptions => self.space.subscriptions.len() + self.free.len() + 2,
            _ => 1,
        }
    }

    pub(super) fn stop(&self) -> Stop {
        self.stops().get(self.focus).copied().unwrap_or(Stop {
            row: Row::Name,
            item: 0,
        })
    }

    /// The subscriptions' lines read again (a key added or gone).
    pub(super) fn refresh(&mut self) {
        self.subs = sub_lines(&self.space);
        self.focus = self.focus.min(self.stops().len() - 1);
    }

    pub(super) fn error(&mut self, text: impl Into<String>) {
        self.note = Note {
            text: text.into(),
            error: true,
        };
    }

    pub(super) fn done(&mut self, text: impl Into<String>) {
        self.note = Note {
            text: text.into(),
            error: false,
        };
    }

    /// The text an input on ROW starts with.
    pub(super) fn text_of(&self, row: Row) -> String {
        let space = &self.space;

        match row {
            Row::Name => space.name.clone(),
            Row::User => space.github.user.clone(),
            Row::Owners => space.github.owners.join(", "),
            Row::SshKey => space.github.ssh_key.clone(),
            Row::Email => space.git.email.clone(),
            Row::Home => space.home.clone(),
            Row::Mcp => space.mcp.join(", "),
            _ => String::new(),
        }
    }

    /// TEXT of the input on STOP into the space. false: refused (the note says why).
    pub(super) fn apply(&mut self, stop: Stop, text: &str) -> bool {
        let text = text.trim();

        let list = || -> Vec<String> {
            text.split(',')
                .map(str::trim)
                .filter(|word| !word.is_empty())
                .map(String::from)
                .collect()
        };

        match stop.row {
            Row::Name if text.is_empty() => {
                self.error("✕ name · 1 letter at least");
                return false;
            }
            Row::Name => self.space.name = text.to_string(),
            Row::Folders => return self.add_folder(text),
            Row::User => self.space.github.user = text.to_string(),
            Row::Owners => self.space.github.owners = list(),
            Row::SshKey => self.space.github.ssh_key = text.to_string(),
            Row::Email => self.space.git.email = text.to_string(),
            Row::Home => self.space.home = text.to_string(),
            Row::Mcp => self.space.mcp = list(),
            _ => return false,
        }

        true
    }

    /// The folder PATH (it must be a dir) into the space, as `~/…`.
    pub(super) fn add_folder(&mut self, path: &str) -> bool {
        if path.is_empty() {
            return false;
        }

        let real = match crate::infra::config::expand(path).canonicalize() {
            Ok(real) if real.is_dir() => real,
            Ok(_) => {
                self.error(format!("✕ {path} · not a folder"));
                return false;
            }
            Err(error) => {
                self.error(format!("✕ {path} · {error}"));
                return false;
            }
        };

        let root = crate::infra::paths::tilde(&real);

        if self.space.roots.contains(&root) {
            self.done(format!("{root} · already a folder"));
            return false;
        }

        self.space.roots.push(root);

        true
    }

    /// The color after (FORWARD) or before the space's.
    pub(super) fn cycle_color(&mut self, forward: bool) {
        let at = COLORS.iter().position(|color| *color == self.space.color).unwrap_or(0);
        let step = if forward { 1 } else { COLORS.len() - 1 };

        self.space.color = COLORS[(at + step) % COLORS.len()].to_string();
    }
}
