//! The thread's chain (`domain::lineage`) in the view bar, right of the title: `↑ 2 earlier ·
//! ⑂ 1 branch` (a click: the sidebar's threads on the chain, unfolded); the chat's 1st row:
//! `continues <title>`. `[` `]` in the chat with an empty prompt: the chain's previous / next thread (the changes
//! and merge views keep theirs).

use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::layout::Rect;

use super::{Exit, View};
use crate::domain::lineage::{self, BRANCH};
use crate::engine::store::{self, Thread};

#[derive(Default)]
pub(super) struct ChainState {
    /// The chain's threads, oldest first (this thread too).
    members: Vec<Thread>,
    /// This thread's index in MEMBERS.
    at: usize,
    /// The label in the last draw (a click: the chain in the sidebar).
    pub(super) rect: Option<Rect>,
}

impl ChainState {
    pub(super) fn read(id: &str) -> ChainState {
        let Some(thread) = store::load(id) else {
            return ChainState::default();
        };

        let members = lineage::members(&thread);
        let at = members.iter().position(|member| member.id == id).unwrap_or(0);

        ChainState {
            members,
            at,
            rect: None,
        }
    }

    /// `↑ 2 earlier · ↓ 1 later · ⑂ 1 branch`; None: a lone thread.
    pub(super) fn label(&self) -> Option<String> {
        let me = self.members.get(self.at).filter(|_| self.members.len() > 1)?;
        let branch = |member: &Thread| lineage::relation_of(member) == Some(BRANCH);
        let later = self.members[self.at + 1..]
            .iter()
            .filter(|member| !branch(member))
            .count();
        let branches = self
            .members
            .iter()
            .filter(|member| member.id != me.id && branch(member))
            .count();
        let mut parts = Vec::new();

        if self.at > 0 {
            parts.push(format!("↑ {} earlier", self.at));
        }

        if later > 0 {
            parts.push(format!("↓ {later} later"));
        }

        if branches > 0 {
            parts.push(format!("⑂ {branches} branch{}", if branches == 1 { "" } else { "es" }));
        }

        Some(parts.join(" · "))
    }

    /// The chat's items before the log: `continues <title>` (a branch: `branch of <title>`).
    pub(super) fn new_chat(&self) -> crate::features::chat::Thread {
        let mut chat = crate::features::chat::Thread::default();

        let (Some(me), Some(parent)) = (self.members.get(self.at), self.parent()) else {
            return chat;
        };

        let verb = ["continues", "branch of"][usize::from(lineage::relation_of(me) == Some(BRANCH))];

        chat.add(crate::features::chat::Item::Note {
            agent: "codehead".into(),
            text: format!(
                "{verb} {} · `[` `]`: the chain's threads",
                parent.title.lines().next().unwrap_or_default()
            ),
            color: crate::ui::theme::pal().subtext0,
        });

        chat
    }

    fn parent(&self) -> Option<&Thread> {
        let parent = self.members.get(self.at)?.parent.as_deref()?;

        self.members.iter().find(|member| member.id == parent)
    }

    /// The chain's thread DELTA steps from this one (oldest first).
    fn step(&self, delta: isize) -> Option<&Thread> {
        self.members.get(self.at.checked_add_signed(delta)?)
    }

    /// The root id of the chain.
    fn root(&self) -> Option<String> {
        self.members.get(self.at).map(lineage::chain_of)
    }
}

impl View {
    /// `[` `]` in the chat with an empty prompt, in a chain: its previous / next thread.
    pub(super) fn key_chain(&mut self, key: KeyEvent) -> Option<bool> {
        let delta = match key.code {
            KeyCode::Char('[') => -1,
            KeyCode::Char(']') => 1,
            _ => return None,
        };

        if !key.modifiers.difference(KeyModifiers::SHIFT).is_empty()
            || !self.prompt.input.is_empty()
            || self.panes.pane != super::Pane::Chat
            || self.chain.members.len() < 2
        {
            return None;
        }

        let edge = ["the chain's 1st thread", "the chain's newest thread"][usize::from(delta > 0)];

        let Some(thread) = self.chain.step(delta) else {
            self.toast(edge);
            return Some(false);
        };

        self.exit = Exit::Open {
            id: thread.id.clone(),
            dir: thread.work_dir(),
            title: thread.title.clone(),
            note: "chain · [ ]: its other threads".into(),
        };

        Some(true)
    }

    /// A click on the chain label: the sidebar's thread list with the chain only, unfolded (a
    /// hidden sidebar shows again).
    pub(super) fn open_chain(&mut self) {
        use crate::features::thread_list::{Mode, ThreadList};

        let Some(root) = self.chain.root() else {
            return;
        };

        if crate::ui::sidebar::hidden() {
            crate::ui::sidebar::toggle();
        }

        let id = self.id.clone();

        self.sidebar
            .list
            .get_or_insert_with(|| ThreadList::new(Mode::Switch, Some(id), None, Vec::new()))
            .show_chain(&root);
        self.sidebar.keys = true;
        self.stream.dirty = true;
    }
}

#[cfg(test)]
#[path = "thread_view_chain_tests.rs"]
mod tests;
