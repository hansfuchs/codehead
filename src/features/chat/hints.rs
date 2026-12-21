//! The host's hints in an error's form (`Kind::Error`): a hairline each, never a band. The agent
//! goes on, so the owner has nothing to answer.

use super::{Item, Level, Note, Thread};

const BLOCKED: &str = "the sandbox blocked ";
const ACCESS: &str = " · the thread's access: quick menu, w";
const SAME: &str = " times in a row: stuck? a message steers it";
const SANDBOX: &str = "ran into the sandbox";

impl Thread {
    /// MESSAGE of AGENT is a hint: its hairline is in the chat.
    pub(super) fn note_hint(&mut self, agent: &str, message: &str) -> bool {
        if let Some(path) = message.strip_prefix(BLOCKED).and_then(|rest| rest.strip_suffix(ACCESS)) {
            self.note_blocked(agent, path);
            return true;
        }

        let Some(call) = message
            .strip_prefix(agent)
            .and_then(|rest| rest.strip_suffix(SAME))
            .and_then(|rest| rest.strip_prefix(" made "))
        else {
            return false;
        };

        self.note(Note {
            under: "a message steers it".into(),
            ..Note::line(agent, format!("made {call} times in a row"))
        });

        true
    }

    /// The sandbox refused PATH to AGENT: 1 hairline per turn, every path under it.
    fn note_blocked(&mut self, agent: &str, path: &str) {
        let turn = self
            .items
            .iter()
            .rposition(|item| matches!(item, Item::Prompt { .. }))
            .unwrap_or(0);
        let earlier = (turn..self.items.len())
            .rev()
            .find(|&i| is_blocked(&self.items[i], agent));

        let Some(i) = earlier else {
            self.note(Note {
                under: format!("{path}\nthe thread's access: quick menu, w"),
                ..Note::line(agent, format!("{SANDBOX}: {}", short(path)))
            });
            return;
        };
        let Some(Item::Note(note)) = self.item_mut(i) else {
            return;
        };

        let (paths, access) = note.under.rsplit_once('\n').unwrap_or_default();
        let count = paths.lines().count() + 1;

        note.under = format!("{paths}\n{path}\n{access}");
        note.head = format!("{SANDBOX} at {count} places");
    }
}

fn is_blocked(item: &Item, agent: &str) -> bool {
    matches!(item, Item::Note(note) if note.agent == agent && note.level == Level::Line && note.head.starts_with(SANDBOX))
}

/// `.claude/agents` of `/home/me/repo/.claude/agents/x.md`: its last 2 parts.
fn short(path: &str) -> String {
    let parts: Vec<&str> = path.trim_end_matches('/').rsplit('/').take(2).collect();

    parts.into_iter().rev().collect::<Vec<_>>().join("/")
}

#[cfg(test)]
#[path = "chat_hints_tests.rs"]
mod tests;
