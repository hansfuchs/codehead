//! The settings tab: a rail of sections on the left, the picked section (a form or its own tab) right of it.

pub(crate) mod harness_tab;
pub(crate) mod mcp_tab;
pub(crate) mod spaces;
pub(crate) mod trackers_tab;

mod draw;
mod form;
mod form_draw;
mod form_key;
mod kinds;
mod mouse;
mod page;
mod page_draw;
mod poll;
mod rail;
mod schema;
mod search;
#[cfg(test)]
mod settings_fixture_tests;

use std::path::PathBuf;

use ratatui::crossterm::event::KeyEvent;
use ratatui::layout::{Position, Rect};

pub(crate) use form::Form;
use kinds::Kind;

use crate::infra::config;

/// A setting of codehead.toml. Env var "": none; what applies while it is unset "": its default in the config.
#[derive(Clone, Copy)]
pub(crate) struct Spec {
    key: &'static str,
    label: &'static str,
    help: &'static str,
    env: &'static str,
    kind: Kind,
    unset: &'static str,
}

impl Spec {
    pub(crate) const fn new(key: &'static str, label: &'static str, help: &'static str) -> Spec {
        Spec {
            key,
            label,
            help,
            env: "",
            kind: Kind::Text,
            unset: "",
        }
    }

    pub(crate) const fn env(mut self, env: &'static str) -> Spec {
        self.env = env;
        self
    }

    pub(crate) const fn kind(mut self, kind: Kind) -> Spec {
        self.kind = kind;
        self
    }

    pub(crate) const fn unset(mut self, unset: &'static str) -> Spec {
        self.unset = unset;
        self
    }
}

/// A group of settings: its 1st setting, its title, what it sets.
#[derive(Clone, Copy)]
pub(crate) struct Section {
    pub(crate) start: usize,
    pub(crate) title: &'static str,
    pub(crate) about: &'static str,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Action {
    None,
    /// The keys leave upward: to the main tabs.
    Header,
}

/// What the rail opens.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Sub {
    /// A space (its page) or `+ new space`.
    Spaces,
    /// A section of the codehead form.
    Codehead,
    Harnesses,
    Mcp,
    Shortcuts,
    /// The repo's issue tracker: `.codehead/tracker.toml`, the Linear key.
    Trackers,
    /// The sequences editor: its own feature, the screen draws it right of the rail and routes its keys.
    Sequences,
    /// The agent cards: the screen's, drawn right of the rail as the sequences editor.
    Agents,
}

pub(crate) struct Settings {
    pub(crate) form: Form,
    pub(crate) harness: Form,
    pub(crate) mcp: mcp_tab::McpTab,
    pub(crate) shortcuts: crate::ui::shortcuts::Tab,
    pub(crate) trackers: trackers_tab::TrackersTab,
    pub(crate) spaces: spaces::SpacesTab,
    pub(crate) sub: Sub,
    /// The keys go to the rail.
    pub(crate) rail: bool,
    rail_hits: Vec<(Rect, usize)>,
    rail_area: Rect,
    rail_offset: usize,
    /// ctrl+f: the search over every setting, while it runs.
    pub(crate) search: Option<search::Search>,
}

impl Settings {
    pub(crate) fn new(path: PathBuf) -> Self {
        Self {
            form: Form::new(path.clone()),
            harness: harness_tab::form(path),
            mcp: mcp_tab::McpTab::new(),
            shortcuts: crate::ui::shortcuts::Tab::new(),
            trackers: trackers_tab::TrackersTab::new(),
            spaces: spaces::SpacesTab::shipped(),
            sub: Sub::Codehead,
            rail: false,
            rail_hits: Vec::new(),
            rail_area: Rect::default(),
            rail_offset: 0,
            search: None,
        }
    }

    /// The repo of the task screen: the trackers edit its tracker.
    pub(crate) fn set_repo(&mut self, repo: Option<&std::path::Path>) {
        self.trackers.set_repo(repo);
    }

    /// SUB opens: an open input of the form left applies, the new form reads the file again (it may have changed).
    pub(crate) fn switch(&mut self, sub: Sub) {
        if sub == self.sub {
            return;
        }

        self.commit();
        self.sub = sub;

        match sub {
            Sub::Codehead => {
                self.form.reload();
            }
            Sub::Harnesses => {
                self.harness.reload();
            }
            Sub::Spaces => self.spaces.reload(),
            Sub::Mcp => self.mcp.enter(),
            Sub::Shortcuts => self.shortcuts.enter(),
            Sub::Trackers => self.trackers.enter(),
            Sub::Sequences | Sub::Agents => {}
        }
    }

    /// The settings tab opens again: a thread may have added its repo to a space.
    pub(crate) fn revisit(&mut self) {
        if self.sub == Sub::Spaces && !self.spaces.holds_esc() {
            self.spaces.reload();
        }
    }

    pub(crate) fn commit(&mut self) {
        match self.sub {
            Sub::Codehead => self.form.commit(),
            Sub::Harnesses => self.harness.commit(),
            Sub::Spaces | Sub::Mcp | Sub::Shortcuts | Sub::Trackers | Sub::Sequences | Sub::Agents => {}
        }
    }

    pub(crate) fn take_applied(&mut self) -> Option<config::File> {
        let codehead = self.form.take_applied();
        let harness = self.harness.take_applied();

        harness.or(codehead)
    }

    /// The keys arrive in the picked section.
    pub(crate) fn focus_input(&mut self) {
        match self.sub {
            Sub::Codehead => self.form.focus_input(),
            Sub::Harnesses => self.harness.focus_input(),
            Sub::Spaces => self.spaces.enter(),
            Sub::Mcp | Sub::Shortcuts | Sub::Trackers | Sub::Sequences | Sub::Agents => {}
        }
    }

    pub(crate) fn paste(&mut self, text: &str) {
        if let Some(search) = &mut self.search {
            search.query.push_str(&text.replace(['\n', '\r'], ""));
            return;
        }

        match self.sub {
            Sub::Codehead => self.form.paste(text),
            Sub::Harnesses => self.harness.paste(text),
            Sub::Spaces => self.spaces.paste(text),
            Sub::Mcp => self.mcp.paste(text),
            Sub::Shortcuts => self.shortcuts.paste(text),
            Sub::Trackers => self.trackers.paste(text),
            Sub::Sequences | Sub::Agents => {}
        }
    }

    pub(crate) fn row_at(&self, at: Position) -> Option<Rect> {
        if let Some((rect, _)) = self.rail_hits.iter().find(|(rect, _)| rect.contains(at)) {
            return Some(*rect);
        }

        if let Some(search) = &self.search {
            return search.row_at(at);
        }

        match self.sub {
            Sub::Codehead => self.form.row_at(at),
            Sub::Harnesses => self.harness.row_at(at),
            Sub::Spaces | Sub::Mcp | Sub::Sequences | Sub::Agents => None,
            Sub::Shortcuts => self.shortcuts.row_at(at),
            Sub::Trackers => self.trackers.row_at(at),
        }
    }

    /// The form the picked section is a part of.
    fn open_form(&self) -> Option<&Form> {
        match self.sub {
            Sub::Codehead => Some(&self.form),
            Sub::Harnesses => Some(&self.harness),
            Sub::Spaces | Sub::Mcp | Sub::Shortcuts | Sub::Trackers | Sub::Sequences | Sub::Agents => None,
        }
    }

    /// The keys are the settings' own, in every section: the rail has them, or the search.
    pub(crate) fn has_keys(&self) -> bool {
        self.rail || self.search.is_some()
    }

    /// An esc closes something here (the search, an input, a page): never a part of esc esc.
    pub(crate) fn holds_esc(&self) -> bool {
        if self.rail || self.search.is_some() {
            return self.search.is_some();
        }

        match self.sub {
            Sub::Codehead | Sub::Harnesses => self
                .open_form()
                .is_some_and(|form| form.typing() || form.page.is_some()),
            Sub::Spaces => self.spaces.holds_esc(),
            Sub::Mcp => self.mcp.holds_esc(),
            Sub::Shortcuts => self.shortcuts.holds_esc(),
            Sub::Trackers => self.trackers.holds_esc(),
            Sub::Sequences | Sub::Agents => false,
        }
    }

    /// A key for the path suggestions of an open input. True: used.
    pub(crate) fn suggestions_key(&mut self, key: KeyEvent) -> bool {
        !self.rail && self.search.is_none() && self.sub == Sub::Codehead && self.form.suggestions_key(key)
    }

    pub(crate) fn key(&mut self, key: KeyEvent) -> Action {
        if self.search.is_some() {
            self.search_key(key);
            return Action::None;
        }

        // the other tabs: ctrl+f is their own filter
        let forms = self.rail || self.open_form().is_some();

        if forms && crate::ui::textarea::is_filter_key(&key) {
            self.commit();
            self.search = Some(search::Search::default());
            return Action::None;
        }

        if self.rail {
            return self.rail_key(key);
        }

        let up = match self.sub {
            Sub::Codehead => self.form.key(key) == Action::Header,
            Sub::Harnesses => self.harness.key(key) == Action::Header,
            Sub::Spaces => !self.spaces.key(key),
            Sub::Mcp => !self.mcp.key(key),
            Sub::Shortcuts => !self.shortcuts.key(key),
            Sub::Trackers => !self.trackers.key(key),
            Sub::Sequences | Sub::Agents => false,
        };

        if up {
            self.rail = true;
        }

        Action::None
    }

    /// Keys of the help bar.
    pub(crate) fn help(&self) -> &'static [(&'static str, &'static str)] {
        if self.search.is_some() {
            return &[("↑↓", "move"), ("enter", "go to it"), ("esc", "back")];
        }

        if self.rail && self.sub == Sub::Spaces {
            return self.spaces.help(true);
        }

        if self.rail {
            return &[
                ("↑↓", "section"),
                ("→ enter", "in"),
                ("ctrl+f", "search"),
                ("↑ at top", "main tabs"),
            ];
        }

        match self.sub {
            Sub::Codehead => self.form.help(),
            Sub::Harnesses => self.harness.help(),
            Sub::Spaces => self.spaces.help(false),
            Sub::Mcp => self.mcp.help(),
            Sub::Shortcuts => self.shortcuts.help(),
            Sub::Trackers => self.trackers.help(),
            Sub::Sequences | Sub::Agents => &[],
        }
    }
}
