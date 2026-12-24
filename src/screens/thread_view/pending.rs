//! Sent messages the log does not show yet, and the way back into the prompt for one that was not sent.
use super::{Value, View, json};

/// A sent message the log does not show yet.
#[derive(Default)]
pub(super) struct Pending {
    pub(super) text: String,
    /// When it was sent (ms).
    pub(super) sent: u64,
    pub(super) error: Option<String>,
    /// The owner's shell commands and the waiting sequence's agent that went along.
    pub(super) context: Vec<String>,
    pub(super) reply_to: Option<String>,
    /// (new, old): the message of a replace.
    pub(super) replace: Option<(String, String)>,
}

/// The clocks of the send and of its log line: 1 machine, a small step of the clock.
const CLOCK_SLACK_MS: u64 = 2_000;

impl Pending {
    pub(super) fn new(text: &str) -> Self {
        Self {
            text: text.to_string(),
            sent: crate::engine::now_ms(),
            ..Self::default()
        }
    }

    /// The text its log line has (a replace: starts with).
    fn logged(&self) -> String {
        self.replace
            .as_ref()
            .map_or_else(|| self.text.clone(), |(new, old)| takeover(&self.text, new, old))
    }

    pub(super) fn is_logged_as(&self, line: &str) -> bool {
        if self.replace.is_some() {
            line.starts_with(&self.logged())
        } else {
            line == self.text
        }
    }

    pub(super) fn draft(&self) -> Value {
        json!({"text": self.text, "logged": self.logged(), "whole": self.replace.is_none(), "sent": self.sent})
    }
}

/// The start of the message NEW gets when it takes over from OLD: the owner's TEXT, then who left.
pub(super) fn takeover(text: &str, new: &str, old: &str) -> String {
    let body = text.strip_prefix(&format!("@{new}")).map_or(text, str::trim_start);

    format!("{body}\n\n(You take over this thread from {old}.")
}

/// The text of UNSENT (a draft file's entry), unless one of LOGGED (time, text) is it.
pub(super) fn never_logged(unsent: &Value, logged: &[(u64, &str)]) -> Option<String> {
    // a draft of an older codehead: the text only
    if let Some(text) = unsent.as_str() {
        return (!logged.iter().any(|(_, line)| *line == text)).then(|| text.to_string());
    }

    let text = unsent["text"].as_str()?;
    let line = unsent["logged"].as_str();
    let whole = unsent["whole"].as_bool().unwrap_or(true);
    let sent = unsent["sent"].as_u64().unwrap_or(0).saturating_sub(CLOCK_SLACK_MS);

    let found = line.is_some_and(|line| {
        logged
            .iter()
            .any(|(at, text)| *at >= sent && if whole { *text == line } else { text.starts_with(line) })
    });

    (!found).then(|| text.to_string())
}

impl View {
    /// The log has the owner's message TEXT: the 1st one that waits for it is done.
    pub(super) fn prompt_logged(&mut self, text: &str) {
        let pending = &mut self.prompt.pending;

        let at = pending
            .iter()
            .position(|sent| sent.error.is_none() && sent.is_logged_as(text))
            .or_else(|| pending.iter().position(|sent| sent.is_logged_as(text)));

        if let Some(at) = at {
            pending.remove(at);
        }

        self.stream.dirty = true;
    }

    /// The host refused the last message (REPLACE: the one of a replace): back in the prompt, with what went along.
    pub(super) fn send_failed(&mut self, replace: bool, error: &str) {
        let error = error.lines().next().unwrap_or_default().to_string();

        let at = self
            .prompt
            .pending
            .iter()
            .rposition(|sent| sent.error.is_none() && sent.replace.is_some() == replace);

        // a replace from the menu: 0 message
        if at.is_none() && replace {
            self.toast(format!("replace: {error}"));
        }

        let Some(at) = at else { return };

        let sent = &mut self.prompt.pending[at];
        let context = std::mem::take(&mut sent.context);
        let reply_to = sent.reply_to.take();

        self.shell_state.shell_ctx.splice(..0, context);
        self.agents.reply_to = self.agents.reply_to.take().or(reply_to);
        self.stream.dirty = true;

        if !self.prompt.input.text().trim().is_empty() {
            self.prompt.pending[at].error = Some(error);
            return;
        }

        let sent = self.prompt.pending.remove(at);

        self.text_back(&sent.text, sent.replace);
        self.toast(format!("not sent: {error} · the message is back in the prompt"));
    }

    /// TEXT in front of what the prompt has; a replace (new, old): with its note, so the next send replaces.
    pub(super) fn text_back(&mut self, text: &str, replace: Option<(String, String)>) {
        let mut text = text.to_string();

        if let Some((new, old)) = &replace {
            let name = format!("@{new}");
            let note = format!("{name}{}", crate::ui::mention::replaces_note(old));

            text = text.replacen(&name, &note, 1);
            self.prompt.replace = replace;
        }

        let typed = if self.prompt.hist_at.take().is_some() {
            self.prompt.draft.clone()
        } else {
            self.prompt.input.text()
        };

        if text.is_empty() {
            text = typed;
        } else if !typed.trim().is_empty() {
            text = format!("{text}\n\n{typed}");
        }

        self.prompt.input.set_text(&text);
        self.prompt.input.move_end();
        self.save_prompt();
    }
}

#[cfg(test)]
#[path = "thread_view_pending_tests.rs"]
mod tests;
