//! One row of an agent's work: the tool calls of one outcome, what codehead saw of them.

use std::cell::OnceCell;
use std::rc::Rc;

use serde_json::Value;

use crate::domain::changes::FileDiff;
use crate::domain::outcome::causes::{self, Cause};
use crate::domain::outcome::ci::{Job, jobs};
use crate::domain::outcome::command::Program;
use crate::domain::outcome::ended::{self, Ended};
use crate::domain::outcome::{self, Class, Sort};
use crate::engine::effects::patch_name;
use crate::engine::store::effect::{Effect, Head, Ran, Touched};
use crate::engine::store::{cut_lines, cut_parts, outputs};

/// The patch of a row, its files parsed once for all of its frames.
type Patch = Rc<Vec<FileDiff>>;

#[derive(Clone, Debug, Default)]
pub(crate) struct Call {
    pub id: String,
    pub name: String,
    pub input: Value,
    /// (ok, output) once the result came.
    pub output: Option<(bool, String)>,
    pub start: u64,
    pub end: u64,
    /// The programs the stand-in saw (`Effect::ran`).
    pub ran: Vec<Ran>,
    pub head: Option<Head>,
    ended: OnceCell<Ended>,
    read: OnceCell<Rc<Read>>,
    whole: OnceCell<Rc<str>>,
    ci: OnceCell<Rc<CiLog>>,
}

/// The CI jobs and the causes in a whole output: a failed-job log can be megabytes.
pub(crate) type CiLog = (Vec<Job>, Vec<Cause>);

/// What the whole output of a call says.
#[derive(Debug, Default)]
pub(crate) struct Read {
    pub lines: usize,
    pub counts: Option<(usize, usize)>,
    pub causes: Vec<Cause>,
}

#[derive(Clone, Debug)]
pub(crate) struct Run {
    pub agent: String,
    pub key: usize,
    /// The key of the first row between the same 2 messages.
    pub stretch: usize,
    pub class: Class,
    pub calls: Vec<Call>,
    pub start: u64,
    pub end: u64,
    /// (calls before it, text).
    pub thoughts: Vec<(usize, String)>,
    /// All that the row changed.
    pub effect: Option<Box<Effect>>,
    /// Its check ran before the last edit.
    pub stale: bool,
    /// Open on its own: the agent stopped while this check is red.
    pub auto: bool,
    patch: OnceCell<Patch>,
}

impl Call {
    pub(crate) fn new(id: &str, name: &str, input: &Value, start: u64) -> Self {
        Self {
            id: id.to_string(),
            name: name.to_string(),
            input: input.clone(),
            start,
            end: start,
            ..Self::default()
        }
    }

    pub(super) fn finish(&mut self, ok: bool, output: &str, end: u64) {
        self.output = Some((ok, output.to_string()));
        self.end = end;
        self.forget();
    }

    /// What was read from the call is stale.
    fn forget(&mut self) {
        self.ended = OnceCell::new();
        self.read = OnceCell::new();
        self.whole = OnceCell::new();
        self.ci = OnceCell::new();
    }

    /// The CI jobs and causes of the whole output, parsed once.
    pub(crate) fn ci_log(&self, thread: &str) -> Rc<CiLog> {
        let parse = || {
            let text = self.whole(thread);

            Rc::new((jobs(&text), causes::causes(&text)))
        };

        self.ci.get_or_init(parse).clone()
    }

    pub(super) fn saw(&mut self, ran: &[Ran], head: Option<&Head>) {
        self.ran.extend_from_slice(ran);
        self.head = head.cloned().or_else(|| self.head.take());
        self.forget();
    }

    /// The turn is over, its output never came.
    pub(super) fn cut(&mut self, how: Ended, at: u64) {
        self.end = at;
        self.ended = OnceCell::from(how);
    }

    pub(crate) fn text(&self, key: &str) -> &str {
        self.input[key].as_str().unwrap_or_default()
    }

    pub(crate) fn command(&self) -> &str {
        self.text("command")
    }

    pub(crate) fn checks(&self) -> Vec<Program> {
        outcome::checks(self.command())
    }

    pub(crate) fn ended(&self) -> &Ended {
        self.ended.get_or_init(|| self.end_seen())
    }

    fn end_seen(&self) -> Ended {
        let Some((ok, output)) = &self.output else {
            return Ended::Running;
        };

        let told = ended::by_harness(self.command(), *ok, output);

        ended::of_checks(&self.checks(), &self.ran, told)
    }

    pub(crate) fn running(&self) -> bool {
        *self.ended() == Ended::Running
    }

    /// The output as the log has it, 0 `Exit code 1` line of the harness.
    pub(crate) fn logged(&self) -> &str {
        self.output.as_ref().map_or("", |(_, output)| bare(output))
    }

    /// The output, whole if the disk of THREAD still has it. Read once.
    pub(crate) fn whole(&self, thread: &str) -> Rc<str> {
        let read = || {
            let whole = cut_parts(self.logged())
                .filter(|_| !thread.is_empty())
                .and_then(|_| std::fs::read_to_string(self.kept(thread)).ok());

            whole.map_or_else(|| self.logged().into(), |text| bare(&text).into())
        };

        self.whole.get_or_init(read).clone()
    }

    /// Where THREAD keeps the whole output of a cut one.
    pub(crate) fn kept(&self, thread: &str) -> std::path::PathBuf {
        outputs::path(thread, &outputs::whole_name(&self.id))
    }

    pub(crate) fn read(&self, thread: &str) -> Rc<Read> {
        self.read.get_or_init(|| Rc::new(self.read_now(thread))).clone()
    }

    fn read_now(&self, thread: &str) -> Read {
        // shortcut: causes need a check's whole output from disk, keep them with the output if threads open slowly
        let exit_line = usize::from(bare(self.logged()).len() < self.logged().len());
        let told = cut_lines(self.logged())
            .filter(|_| self.checks().is_empty())
            .map(|lines| lines.saturating_sub(exit_line));
        if let Some(lines) = told {
            return Read {
                lines,
                ..Read::default()
            };
        }

        let text = self.whole(thread);
        let checked = (!self.checks().is_empty()).then_some(&*text);

        Read {
            lines: text.lines().count(),
            counts: checked.and_then(causes::test_counts),
            causes: checked.map_or_default(causes::causes),
        }
    }
}

/// OUTPUT without the line the harness puts before a failed one.
fn bare(output: &str) -> &str {
    let rest = output.strip_prefix("Exit code ").and_then(|rest| rest.split_once('\n'));

    match rest {
        Some((code, rest)) if code.chars().all(|letter| letter.is_ascii_digit()) => rest,
        _ if output.starts_with("Exit code ") && output.len() < 14 => "",
        _ => output,
    }
}

impl Run {
    pub(crate) fn new(agent: &str, key: usize, class: Class, start: u64) -> Self {
        Self {
            agent: agent.to_string(),
            key,
            stretch: key,
            class,
            calls: Vec::new(),
            start,
            end: start,
            thoughts: Vec::new(),
            effect: None,
            stale: false,
            auto: false,
            patch: OnceCell::new(),
        }
    }

    /// 0 rows in the chat: bookkeeping, or all its calls went to other rows.
    pub(crate) fn hidden(&self) -> bool {
        self.class.sort == Sort::Hidden || self.calls.is_empty() && self.effect.is_none()
    }

    pub(crate) fn holds(&self, id: &str) -> bool {
        self.calls.iter().any(|call| call.id == id)
    }

    pub(crate) fn running(&self) -> bool {
        self.calls.iter().any(Call::running)
    }

    /// The turn is over: its calls without a result ended with it, HOW.
    pub(super) fn cut(&mut self, how: &Ended, at: u64) {
        for call in self.calls.iter_mut().filter(|call| call.running()) {
            call.cut(how.clone(), at);
        }
    }

    /// The call of the row's present state.
    pub(crate) fn last(&self) -> Option<&Call> {
        self.calls.last()
    }

    pub(super) fn push(&mut self, call: Call) {
        self.patch = OnceCell::new();
        self.calls.push(call);
    }

    /// A call of the row ended at TS: a failed edit changed 0 lines.
    pub(super) fn ended(&mut self, ts: u64) {
        self.patch = OnceCell::new();
        self.end = ts;
    }

    /// Call AT leaves the row: the thoughts before it.
    pub(super) fn drop_call(&mut self, at: usize) -> Vec<String> {
        let (own, mut rest): (Vec<_>, Vec<_>) = std::mem::take(&mut self.thoughts)
            .into_iter()
            .partition(|(before, _)| *before == at);

        for (before, _) in &mut rest {
            *before -= usize::from(*before > at);
        }

        self.patch = OnceCell::new();
        self.calls.remove(at);
        self.thoughts = rest;

        own.into_iter().map(|(_, text)| text).collect()
    }

    pub(crate) fn files(&self) -> &[Touched] {
        self.effect.as_ref().map_or(&[], |effect| &effect.files)
    }

    pub(super) fn set_effect(&mut self, effect: &Effect) {
        self.patch = OnceCell::new();
        self.effect = Some(Box::new(Effect {
            head: None,
            ran: Vec::new(),
            ..effect.clone()
        }));
    }

    /// The net patch of the row: from the disk of THREAD, else from the edit tools' own words.
    pub(crate) fn patch(&self, thread: &str) -> Patch {
        let read = || {
            let row = self.effect.as_ref().map_or("", |effect| effect.row.as_str());
            let kept = std::fs::read_to_string(outputs::path(thread, &patch_name(row))).ok();

            let files = match kept.filter(|_| !row.is_empty() && !thread.is_empty()) {
                Some(text) => crate::domain::changes::parse(&text),
                None => super::call_diff::files(&self.calls),
            };

            Rc::new(files)
        };

        self.patch.get_or_init(read).clone()
    }

    /// The first place to go to: a changed file, the place of a check's error.
    pub(crate) fn first_place(&self, thread: &str) -> Option<(String, u32)> {
        let changed = self
            .patch(thread)
            .first()
            .map(|file| (file.path.clone(), file.first_line()));

        changed.or_else(|| {
            let read = self.last()?.read(thread);
            let place = read.causes.iter().flat_map(|cause| &cause.places).next()?;

            Some((place.file.clone(), u32::try_from(place.line).unwrap_or(1)))
        })
    }

    /// The time its calls took, calls side by side once: `now` ends a running one.
    pub(crate) fn millis(&self, now: u64) -> u64 {
        let mut spans: Vec<(u64, u64)> = self
            .calls
            .iter()
            .map(|call| (call.start, if call.running() { now.max(call.start) } else { call.end }))
            .collect();
        let (mut sum, mut until) = (0, 0);

        spans.sort_unstable();

        for (start, end) in spans {
            sum += end.saturating_sub(start.max(until));
            until = until.max(end);
        }

        sum
    }
}

#[cfg(test)]
#[path = "chat_run_tests.rs"]
mod tests;
