use super::{Duration, Exit, MouseEvent, View, chat, json};

impl View {
    /// A picker result: redraw, or the answer to the host. True: the picker took the key.
    pub(super) fn ask_act(&mut self, act: crate::features::chat::ask::Act) -> bool {
        match act {
            crate::features::chat::ask::Act::Pass => false,
            crate::features::chat::ask::Act::Changed => {
                self.stream.dirty = true;
                true
            }
            // the space's subscription ask: 1 added or signed in here, 0 host ask
            crate::features::chat::ask::Act::Answer(answer)
                if answer["id"].as_str().is_some_and(|id| id.starts_with("space:")) =>
            {
                self.answer_space_ask(&answer);
                true
            }
            // the sequence's wait: its step (sequence_answer with the prompt's note, sequence_role), 0 host ask
            crate::features::chat::ask::Act::Answer(answer)
                if answer["id"].as_str().is_some_and(|id| id.starts_with("flow:")) =>
            {
                answer_sequence_wait(self, &answer)
            }
            crate::features::chat::ask::Act::Answer(answer) => {
                self.ask.sent = true;
                self.stream.dirty = true;
                self.host("answer", answer);
                true
            }
        }
    }

    /// A key of the sequence box asks for ACT.
    pub(super) fn sequence_act(&mut self, agent: &str, act: crate::features::sequences::sequence_bar::Act) {
        match act {
            crate::features::sequences::sequence_bar::Act::None => {}
            crate::features::sequences::sequence_bar::Act::Host(op, mut command) => {
                command["agent"] = json!(agent);
                command["shown"] = self.shown_step(agent);
                self.host(op, command);
            }
            crate::features::sequences::sequence_bar::Act::Answer(choice) => {
                // the prompt's text: the owner's note to the agent
                answer_sequence(self, agent, &choice);
            }
            crate::features::sequences::sequence_bar::Act::Edit(slug) => {
                self.exit = Exit::Home(crate::screens::quick_menu::Home::Sequences(Some(slug)));
            }
        }
    }

    /// The step AGENT's row shows: the host refuses a skip or an answer for another one.
    fn shown_step(&self, agent: &str) -> serde_json::Value {
        let bar = self.sequence_bars.iter().find(|bar| bar.agent == agent);

        json!(bar.and_then(|bar| bar.state.as_ref()).map(|state| state.node))
    }

    pub(super) fn mention_open(&self) -> bool {
        self.prompt.mention.is_open(&self.prompt.input, &self.agents.reach())
    }

    /// A dropdown of the prompt shows: @, commands, # shortcuts, paths.
    pub(super) fn prompt_dropdown(&mut self) -> bool {
        self.mention_open()
            || self.prompt.command.is_open(&self.prompt.input)
            || self.prompt.shortcuts.is_open(&self.prompt.input)
            || self.prompt.paths.is_open(&self.prompt.input)
    }

    /// A new ask may take the focus: it shows, an empty prompt and 0 keys for 1 s.
    pub(super) fn ask_may_focus(&self) -> bool {
        !self.chat_idle()
            && self.prompt.input.text().trim().is_empty()
            && self
                .keys
                .last_key
                .is_none_or(|at| at.elapsed() >= Duration::from_secs(1))
    }

    /// Bind the picker to the 1st open ask.
    pub(super) fn sync_ask(&mut self) {
        // a sequence's wait never takes the keys: the owner may want to write first (tab: the choices)
        let focus = self.ask_may_focus()
            && self
                .thread
                .asks
                .first()
                .is_none_or(|ask| ask.tool != crate::engine::sequences::run::WAIT_TOOL);

        self.ask.sync_with(self.thread.asks.first(), focus);
    }

    /// The sequences' waits and the space's subscription ask as the last open asks, after the agents'. True: changed.
    pub(super) fn place_sequence_ask(&mut self) -> bool {
        let want: Vec<chat::Ask> = self
            .sequence_bars
            .iter()
            .filter_map(crate::features::sequences::sequence_bar::SequenceBar::wait_ask)
            .chain(self.agents.space_ask.clone())
            .collect();
        let asks = &mut self.thread.asks;
        let count = asks.len();
        let have: Vec<usize> = (0..count).filter(|&i| view_own(&asks[i])).collect();
        let at_end = have.iter().enumerate().all(|(nth, &i)| i == count - have.len() + nth);
        if at_end && have.len() == want.len() && have.iter().zip(&want).all(|(&i, wait)| asks[i].id == wait.id) {
            return false;
        }

        asks.retain(|ask| !view_own(ask));
        asks.extend(want);

        true
    }

    /// A sequence row per member, in the members' order (a new member: its row, a gone one: 0 row).
    pub(super) fn sync_sequencebars(&mut self) {
        let mut bars = std::mem::take(&mut self.sequence_bars);

        for member in &self.agents.members {
            self.sequence_bars.push(member_sequence(&mut bars, member, &self.id));
        }
    }

    /// A mouse event on the sequence rows: a click that opens a box closes the others. True: used.
    pub(super) fn sequence_mouse(&mut self, event: MouseEvent) -> bool {
        let mut bars = self.sequence_bars.iter_mut().enumerate();
        let Some((i, agent, act)) = bars.find_map(|(i, bar)| bar.mouse(event).map(|act| (i, bar.agent.clone(), act)))
        else {
            return false;
        };

        self.sequence_act(&agent, act);

        if self.sequence_bars[i].is_open() {
            close_other_sequences(self, i);
        }

        true
    }

    /// The sequence box of AGENT open (PICK: on the sequences to switch to); every other box closed.
    pub(super) fn open_sequence(&mut self, agent: &str, pick: bool) {
        if !self.sequence_bars.iter().any(|bar| bar.agent == agent) {
            self.sync_sequencebars();
        }

        for bar in &mut self.sequence_bars {
            open_or_close_bar(agent, pick, bar);
        }

        self.stream.dirty = true;
    }

    /// `place_sequence_ask`, then the picker on the 1st ask.
    pub(super) fn sync_sequence_ask(&mut self) {
        let first = self.thread.asks.first().map(|ask| ask.id.clone());

        if !self.place_sequence_ask() {
            return;
        }

        self.drop_stale_choice();

        if self.thread.asks.first().map(|ask| ask.id.clone()) != first {
            self.sync_ask();
        }

        self.stream.dirty = true;
    }
}

fn open_or_close_bar(agent: &str, pick: bool, bar: &mut crate::features::sequences::sequence_bar::SequenceBar) {
    if bar.agent != agent {
        bar.close();
        return;
    }

    if pick {
        bar.pick();
    } else {
        bar.open();
    }
}

fn member_sequence(
    bars: &mut Vec<crate::features::sequences::sequence_bar::SequenceBar>,
    member: &str,
    id: &str,
) -> crate::features::sequences::sequence_bar::SequenceBar {
    if let Some(index) = bars.iter().position(|sequence| sequence.agent == member) {
        return bars.remove(index);
    }

    let mut sequence = crate::features::sequences::sequence_bar::SequenceBar::new(member);

    sequence.tick(id, true);
    sequence
}

pub(super) fn answer_sequence_wait(view: &mut View, answer: &serde_json::Value) -> bool {
    let option = answer["option"].as_str().unwrap_or_default().to_string();
    let empty = view.prompt.input.text().trim().is_empty();
    let id = answer["id"].as_str().unwrap_or_default().to_string();
    let Some(bar_index) = view
        .sequence_bars
        .iter()
        .position(|bar| bar.wait_ask().is_some_and(|ask| ask.id == id))
    else {
        return true;
    };

    // a gate's outcome back to a step needs the owner's words what to change: the prompt's next send answers the gate
    if empty && option != "approve" && view.sequence_bars[bar_index].waits_gate() {
        view.arm_choice(bar_index, &id, &option);
        view.stream.dirty = true;
        return true;
    }

    view.gate_choice = None;

    if let Some(act) = view.sequence_bars[bar_index].wait_answer(&option) {
        let agent = view.sequence_bars[bar_index].agent.clone();

        view.sequence_act(&agent, act);
    }

    view.sync_sequence_ask();
    view.stream.dirty = true;

    true
}

fn close_other_sequences(view: &mut View, index: usize) {
    view.sequence_bars
        .iter_mut()
        .enumerate()
        .filter(|(other, _)| *other != index)
        .for_each(|(_, sequence)| sequence.close());
}

fn answer_sequence(view: &mut View, agent: &str, choice: &str) {
    // as in a message: a `#shortcut` is its text, a paste its file
    let note = crate::domain::shortcuts::expand(view.prompt.input.text().trim());
    let note = view.with_attachments(note);

    if !note.is_empty() {
        view.prompt.input.load_text("");
        view.prompt.attachments.clear();
    }

    view.prompt.gate_note = (!note.is_empty()).then(|| note.clone());

    view.host(
        "flow_answer",
        json!({"op": "flow_answer", "agent": agent, "choice": choice, "note": note, "shown": view.shown_step(agent)}),
    );
    view.toast(if note.is_empty() {
        format!("sequence: {choice}")
    } else {
        format!("sequence: {choice} · with your note")
    });
}

/// ASK is the view's own: a sequence's wait or the space's subscription ask (0 host ask).
fn view_own(ask: &chat::Ask) -> bool {
    ask.tool == crate::engine::sequences::run::WAIT_TOOL || ask.tool == crate::domain::chat::SPACE_TOOL
}
