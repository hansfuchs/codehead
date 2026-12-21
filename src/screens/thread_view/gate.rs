//! A sequence's wait (a gate, a loop or a check at its max) and the prompt: what ctrl+enter does while
//! the sequence waits. A message goes to the waiting agent and the wait stays. A gate's outcome back
//! to a step (`changes`) picked with an empty prompt is armed: the next ctrl+enter answers the
//! gate with it, the prompt's text says what to change.

use super::View;

/// A gate's outcome picked with 0 text yet.
pub(super) struct ArmedChoice {
    /// The id of the sequence's ask.
    ask: String,
    choice: String,
    /// The step the outcome goes back to.
    target: String,
}

impl View {
    /// The agent whose sequence's wait is the 1st open ask (the one the picker shows).
    pub(super) fn waiting_agent(&self) -> Option<String> {
        let ask = self
            .thread
            .asks
            .first()
            .filter(|ask| ask.tool == crate::engine::sequences::run::WAIT_TOOL)?;

        self.sequence_bars
            .iter()
            .find(|bar| bar.wait_ask().is_some_and(|wait| wait.id == ask.id))
            .map(|bar| bar.agent.clone())
    }

    /// The armed outcome of the shown wait. None: 0 armed, or its wait is gone.
    fn armed_choice(&self) -> Option<&ArmedChoice> {
        let ask = self.thread.asks.first()?;

        self.gate_choice.as_ref().filter(|armed| armed.ask == ask.id)
    }

    /// Outcome CHOICE of the gate of sequence row BAR, picked with an empty prompt: the prompt takes
    /// the keys, its next send answers the gate.
    pub(super) fn arm_choice(&mut self, bar: usize, ask: &str, choice: &str) {
        let target = self.sequence_bars[bar].outcome_target(choice).unwrap_or_default();

        self.gate_choice = Some(ArmedChoice {
            ask: ask.to_string(),
            choice: choice.to_string(),
            target,
        });
        self.ask.focus = false;
    }

    /// Esc: the armed outcome goes. True: 1 was armed.
    pub(super) fn disarm_choice(&mut self) -> bool {
        let armed = self.armed_choice().is_some();

        self.gate_choice = None;
        self.stream.dirty |= armed;

        armed
    }

    /// The armed outcome whose wait is gone (answered, skipped, the sequence switched) goes.
    pub(super) fn drop_stale_choice(&mut self) {
        if self.armed_choice().is_none() {
            self.gate_choice = None;
        }
    }

    /// ctrl+enter: the armed outcome with the prompt's text, else the message (a sequence waits: to
    /// its agent, the wait stays).
    pub(super) fn submit_at_wait(&mut self) {
        let text = self.prompt.input.text();

        if self.shell_mode() || text.trim().is_empty() {
            self.submit();
            return;
        }

        if let Some(armed) = self.armed_choice() {
            let answer = serde_json::json!({"id": armed.ask, "option": armed.choice});

            super::sequence::answer_sequence_wait(self, &answer);
            return;
        }

        self.agents.reply_to = self.waiting_agent();
        self.submit();
        self.agents.reply_to = None;
    }

    /// What the keys do while a sequence's wait shows, for the prompt's bottom border: the 1st text
    /// that fits WIDTH columns. None: 0 wait shown, or the picker's own keys (0 prompt text).
    pub(super) fn wait_hint(&self, width: usize) -> Option<String> {
        let agent = self.waiting_agent()?;
        let filled = !self.prompt.input.is_empty();

        let texts = match (self.ask.focus, self.armed_choice()) {
            (true, _) if filled => vec![" enter: pick · your text goes along as the note ".to_string()],
            (true, _) => return None,
            (false, Some(armed)) => armed_texts(armed),
            (false, None) => message_texts(&agent, self.waits_gate(&agent)),
        };

        texts.into_iter().find(|text| text.chars().count() <= width)
    }

    fn waits_gate(&self, agent: &str) -> bool {
        self.sequence_bars
            .iter()
            .any(|bar| bar.agent == agent && bar.waits_gate())
    }
}

/// The waiting AGENT first, then the @named ones.
pub(super) fn wait_recipients(mut recipients: Vec<String>, agent: String) -> Vec<String> {
    if !recipients.contains(&agent) {
        recipients.insert(0, agent);
    }

    recipients
}

fn armed_texts(armed: &ArmedChoice) -> Vec<String> {
    let choice = &armed.choice;

    vec![
        format!(
            " {choice} · back to {}: type what to change · ctrl+enter: send · esc: cancel ",
            armed.target
        ),
        format!(" {choice}: type what to change · ctrl+enter: send · esc: cancel "),
        format!(" {choice}: ctrl+enter sends · esc "),
    ]
}

fn message_texts(agent: &str, gate: bool) -> Vec<String> {
    let wait = if gate { "gate" } else { "wait" };

    vec![
        format!(" ctrl+enter: message to @{agent}, the {wait} stays · shift+tab: answer "),
        format!(" ctrl+enter: message, the {wait} stays · shift+tab: answer "),
        format!(" ctrl+enter: message, the {wait} stays "),
    ]
}
