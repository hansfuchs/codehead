//! `>sandbox`: the owner lets an agent of this thread out of its sandbox, or back in. Its idle
//! session ends (the host's `sandbox` op, owner only), the next message resumes it in the new
//! box. An agent never sets it: 0 agent op, 0 MCP tool, the thread record is read only inside
//! the sandbox.

use super::{Duration, Msg, View, client, store};
use crate::features::prompt_input::command::{SandboxRow, SandboxState};

impl View {
    /// The `>sandbox` rows and the cards' badges after a change of the roster or the record.
    pub(super) fn sync_sandbox(&mut self) {
        let thread = store::load(&self.id);
        let off = crate::engine::remote::tier_of(thread.as_ref()) == crate::infra::sandbox::Tier::Off;
        let walled = thread.as_ref().is_some_and(|thread| thread.space.is_some()) && self.agents.spaces.len() >= 2;

        let rows: Vec<SandboxRow> = self
            .agents
            .members
            .iter()
            .map(|name| {
                let profile_off = self
                    .agents
                    .roster
                    .iter()
                    .any(|agent| agent.name == *name && agent.unsandboxed);
                let outside = thread.as_ref().is_some_and(|thread| thread.outside_sandbox(name));

                let state = behind_wall(state_of(off || profile_off, outside), outside, walled);

                SandboxRow {
                    name: name.clone(),
                    state,
                }
            })
            .collect();

        self.agents.outside = outside(&rows);
        self.prompt.command.agents = rows;
    }

    /// `>sandbox` row ROW (None: all agents): out of this thread's sandbox, or (all of them out
    /// already) back in. A mid-turn agent: 0 change.
    pub(super) fn toggle_sandbox(&mut self, row: Option<usize>) {
        let rows = self.prompt.command.agents.clone();

        let targets: Vec<&SandboxRow> = match row {
            Some(i) => rows.get(i).into_iter().collect(),
            None => rows.iter().filter(|row| row.state != SandboxState::Off).collect(),
        };
        if let [only] = targets[..]
            && only.state == SandboxState::Off
        {
            return self.toast(format!(
                "{} runs 0 sandbox anyway: its profile / the setting",
                only.name
            ));
        }

        let out = targets.iter().any(|row| moves_out(row.state));
        let names: Vec<String> = targets
            .iter()
            .filter(|row| moves_out(row.state) == out && row.state != SandboxState::Off)
            .map(|row| row.name.clone())
            .collect();
        if names.is_empty() {
            return self.toast("sandbox: 0 agent to move");
        }

        if let Some(busy) = names.iter().find(|name| self.thread.busy.contains(*name)) {
            return self.toast(format!("{busy} is mid-turn"));
        }

        self.move_sandbox(names, out);
    }

    /// NAMES leave this thread's sandbox (OUT) or go back in. 0 host: 0 session runs, the record
    /// is all. A host ends their idle sessions: its calls run off the UI thread (5 s max each),
    /// the rows change at once, the result comes as a toast.
    fn move_sandbox(&mut self, names: Vec<String>, out: bool) {
        let done = moved_toast(&names, out);

        if !client::alive(&self.id) {
            let saved = in_record(&self.id, &names, out);

            self.sync_sandbox();
            return self.toast(saved.map_or_else(|error| format!("sandbox: {error}"), |()| done));
        }

        let (id, tx) = (self.id.clone(), self.tx.clone());

        moved_rows(&mut self.prompt.command.agents, &names, out);
        self.agents.outside = outside(&self.prompt.command.agents);

        std::thread::spawn(move || {
            let toast = match through_host(&id, &names, out) {
                Ok(()) => done,
                Err(error) => format!("sandbox: {error}"),
            };

            let _ = tx.send(Msg::Toast(toast));
        });
    }
}

/// NAMES of thread ID out of the sandbox (OUT) or back in, in its record (0 host runs).
fn in_record(id: &str, names: &[String], out: bool) -> Result<(), String> {
    store::update(id, |thread| {
        for name in names {
            thread.set_outside_sandbox(name, out);
        }
    })?;

    Ok(())
}

/// The rows of NAMES as the host leaves them (OUT: outside), before it answers.
fn moved_rows(rows: &mut [SandboxRow], names: &[String], out: bool) {
    let state = if out {
        SandboxState::Outside
    } else {
        SandboxState::Inside
    };

    for row in rows.iter_mut().filter(|row| names.contains(&row.name)) {
        row.state = state;
    }
}

/// The agents of ROWS out of this thread's sandbox.
fn outside(rows: &[SandboxRow]) -> Vec<String> {
    rows.iter()
        .filter(|row| row.state == SandboxState::Outside)
        .map(|row| row.name.clone())
        .collect()
}

/// NAMES of thread ID out of the sandbox (OUT) or back in, through its host (owner op `sandbox`).
fn through_host(id: &str, names: &[String], out: bool) -> Result<(), String> {
    for name in names {
        client::send_within(
            id,
            &serde_json::json!({"op": "sandbox", "agent": name, "out": out}),
            Duration::from_secs(5),
        )?;
    }

    Ok(())
}

fn moved_toast(names: &[String], out: bool) -> String {
    let verb = if names.len() == 1 { "runs" } else { "run" };

    let place = if out {
        "outside the sandbox"
    } else {
        "in the sandbox again"
    };

    format!("{} {verb} {place} in this thread", names.join(", "))
}

/// Where an agent runs: OFF (0 sandbox: the setting, its profile), OUTSIDE (let out here).
fn state_of(off: bool, outside: bool) -> SandboxState {
    match (off, outside) {
        (true, _) => SandboxState::Off,
        (false, true) => SandboxState::Outside,
        (false, false) => SandboxState::Inside,
    }
}

/// STATE in a WALLED thread (a thread of a space, 2+ spaces: wall 7): 0 sandbox runs once the
/// owner let it out here (OUTSIDE), else it waits on the owner.
fn behind_wall(state: SandboxState, outside: bool, walled: bool) -> SandboxState {
    match (state, outside) {
        (SandboxState::Off, true) if walled => SandboxState::Outside,
        (SandboxState::Off, false) if walled => SandboxState::Unconfirmed,
        _ => state,
    }
}

/// An agent in STATE leaves on `>sandbox` (else it goes back in).
fn moves_out(state: SandboxState) -> bool {
    matches!(state, SandboxState::Inside | SandboxState::Unconfirmed)
}
