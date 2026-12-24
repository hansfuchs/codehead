//! The rows of an agent's work between 2 of its messages (a stretch): a call goes to the open row of its outcome.

use super::super::run::{Call, Run};
use super::super::{Item, Thread};
use crate::domain::outcome::command::{formatter, programs};
use crate::domain::outcome::ended::Ended;
use crate::domain::outcome::{Class, Sort, class};
use crate::engine::store::Event;
use crate::engine::store::effect::Effect;

/// Most items back a result looks for its call.
const REACH: usize = 64;

/// The last change of the thread's files.
#[derive(Clone, Debug, Default)]
pub(crate) struct Change {
    pub at: u64,
    /// The call that made it, empty: the owner.
    pub call: String,
}

fn edited(same: &str) -> Class {
    Class {
        sort: Sort::Edited,
        same: same.to_string(),
    }
}

impl Thread {
    pub(super) fn run_mut(&mut self, i: usize) -> Option<&mut Run> {
        match self.item_mut(i)? {
            Item::Run(run) => Some(run),
            _ => None,
        }
    }

    pub(super) fn run_at(&self, i: usize) -> Option<&Run> {
        match self.items.get(i)? {
            Item::Run(run) => Some(run),
            _ => None,
        }
    }

    fn open_of(&self, agent: &str) -> &[usize] {
        self.open_run.get(agent).map_or(&[], Vec::as_slice)
    }

    /// The last open row of AGENT that the owner sees.
    pub(super) fn last_open(&mut self, agent: &str) -> Option<&mut Run> {
        let seen = |i: &&usize| self.run_at(**i).is_some_and(|run| !run.hidden());
        let last = self.open_of(agent).iter().filter(seen).max().copied()?;

        self.run_mut(last)
    }

    /// The open row of the subagent that call ID of AGENT started: it tells how it ended.
    pub(super) fn delegated_open(&self, agent: &str, id: &str) -> bool {
        self.open_of(agent)
            .iter()
            .filter_map(|&i| self.run_at(i))
            .any(|run| run.class.sort == Sort::Delegated && run.holds(id))
    }

    /// A new open row of AGENT.
    fn new_run(&mut self, agent: &str, class: Class, start: u64) -> usize {
        let at = self.items.len();

        // the edited row takes the place of the agent's `looked` row further up
        if class.sort == Sort::Edited
            && let Some(first) = self.open_of(agent).first()
        {
            self.touched.set(self.touched.get().min(*first));
        }

        self.runs += 1;
        let mut run = Run::new(agent, self.runs, class, start);

        if let Some(first) = self.open_run.get(agent).and_then(|open| open.first())
            && let Some(Item::Run(first)) = self.items.get(*first)
        {
            run.stretch = first.stretch;
        }

        self.items.push(Item::Run(run));
        self.open_run.entry(agent.to_string()).or_default().push(at);

        at
    }

    /// The open row of AGENT for CLASS, else a new one.
    fn run_for(&mut self, agent: &str, class: Class, start: u64) -> usize {
        let open = self
            .open_of(agent)
            .iter()
            .copied()
            .find(|&i| self.run_at(i).is_some_and(|run| run.class == class));

        open.unwrap_or_else(|| self.new_run(agent, class, start))
    }

    /// The rows that hold call ID of AGENT.
    fn runs_with(&self, agent: &str, id: &str) -> Vec<usize> {
        let from = self.items.len().saturating_sub(REACH);
        let mut at: Vec<usize> = self.open_of(agent).to_vec();

        at.extend(from..self.items.len());
        at.sort_unstable();
        at.dedup();
        at.retain(|&i| self.run_at(i).is_some_and(|run| run.agent == agent && run.holds(id)));

        at
    }

    pub(super) fn place_call(&mut self, event: &Event, agent: &str, call: Call) {
        let class = class(&call.name, &call.input);
        let hidden = class.sort == Sort::Hidden;

        // a push starts new checks of the pull request: the old ones keep their row
        if programs(call.command()).iter().any(|program| program.git() == "push") {
            self.close_runs(agent, Sort::Ci);
        }

        let i = self.run_for(agent, class, event.ts);

        // the thoughts wait for a call that has a row
        let before = if hidden {
            Vec::new()
        } else {
            self.pending.remove(agent).unwrap_or_default()
        };

        if let Some(run) = self.run_mut(i) {
            let at = run.calls.len();

            run.thoughts.extend(before.into_iter().map(|thought| (at, thought)));
            run.push(call);
            run.end = event.ts;
        }
    }

    fn close_runs(&mut self, agent: &str, sort: Sort) {
        let closed: Vec<usize> = self
            .open_of(agent)
            .iter()
            .copied()
            .filter(|&i| self.run_at(i).is_some_and(|run| run.class.sort == sort))
            .collect();

        if let Some(open) = self.open_run.get_mut(agent) {
            open.retain(|i| !closed.contains(i));
        }
    }

    fn with_call(&mut self, i: usize, id: &str, change: impl FnOnce(&mut Call)) {
        let call = self
            .run_mut(i)
            .and_then(|run| run.calls.iter_mut().find(|call| call.id == id));

        if let Some(call) = call {
            change(call);
        }
    }

    /// What codehead saw of a call, before its result comes.
    pub(super) fn place_effect(&mut self, event: &Event, agent: &str, effect: &Effect) {
        if !effect.files.is_empty() {
            self.place_files(event, agent, effect);
        }

        for i in self.runs_with(agent, &effect.id) {
            self.with_call(i, &effect.id, |call| call.saw(&effect.ran, effect.head.as_ref()));
        }

        if !effect.ran.is_empty() {
            self.check_landed(agent, &effect.id);
        }
    }

    fn place_files(&mut self, event: &Event, agent: &str, effect: &Effect) {
        let holder = self.runs_with(agent, &effect.id).first().copied();
        let sort = holder.and_then(|i| self.run_at(i)).map(|run| run.class.sort);
        let kept = matches!(
            sort,
            Some(
                Sort::Checked | Sort::Committed | Sort::Took | Sort::Published | Sort::Ci | Sort::Delegated | Sort::Web
            )
        );
        let same = self.edited_class(agent, effect, holder);
        let alone = |i: &usize| !kept && self.run_at(*i).is_some_and(|run| run.calls.len() == 1);

        let target = self
            .row_of(agent, effect, &same)
            .or_else(|| holder.filter(alone))
            .unwrap_or_else(|| self.new_run(agent, same.clone(), event.ts));

        if let Some(from) = holder.filter(|from| *from != target) {
            self.take_call(from, target, &effect.id, !kept);
        }

        if let Some(run) = self.run_mut(target) {
            run.class = same;
            run.set_effect(effect);
            run.end = event.ts;
        }

        self.edit_landed(Change {
            at: event.ts,
            call: effect.id.clone(),
        });
    }

    /// The edited row EFFECT belongs to: by its name, else the open one without a name yet.
    fn row_of(&self, agent: &str, effect: &Effect, same: &Class) -> Option<usize> {
        let from = self.items.len().saturating_sub(REACH);
        let of_row = |run: &Run| run.agent == agent && run.effect.as_ref().is_some_and(|known| known.row == effect.row);
        let named = |i: &usize| self.run_at(*i).is_some_and(of_row);

        let nameless = |i: &usize| {
            self.run_at(*i)
                .is_some_and(|run| run.class == *same && run.effect.is_none())
        };

        (from..self.items.len())
            .rev()
            .find(named)
            .or_else(|| self.open_of(agent).iter().copied().find(nameless))
    }

    /// What nobody wrote by hand has a row of its own, as a formatter's or a subagent's files.
    fn edited_class(&self, agent: &str, effect: &Effect, holder: Option<usize>) -> Class {
        let call = holder
            .and_then(|i| self.run_at(i))
            .and_then(|run| run.calls.iter().find(|call| call.id == effect.id));
        let own = effect.turn
            || call.is_some_and(|call| {
                formatter(call.command()).is_some() || crate::engine::subagents::is_sub_tool(&call.name)
            });
        let other =
            |run: &Run| run.class == edited("") && run.effect.as_ref().is_some_and(|known| known.row != effect.row);
        let taken = self.open_of(agent).iter().any(|&i| self.run_at(i).is_some_and(other));

        edited(if own || taken { &effect.row } else { "" })
    }

    /// Call ID from row FROM to row TO, with the thoughts before it; MOVES false: a copy.
    fn take_call(&mut self, from: usize, to: usize, id: &str, moves: bool) {
        let Some(source) = self.run_mut(from) else { return };
        let Some(at) = source.calls.iter().position(|call| call.id == id) else {
            return;
        };

        let call = source.calls[at].clone();
        let thoughts = if moves { source.drop_call(at) } else { Vec::new() };

        if let Some(target) = self.run_mut(to).filter(|run| !run.holds(id)) {
            let at = target.calls.len();

            target.thoughts.extend(thoughts.into_iter().map(|text| (at, text)));
            target.push(call);
        }
    }

    pub(super) fn place_result(&mut self, event: &Event, agent: &str, id: &str, ok: bool, output: &str) {
        let holders = self.runs_with(agent, id);

        for &i in &holders {
            self.with_call(i, id, |call| call.finish(ok, output, event.ts));
            self.run_mut(i).into_iter().for_each(|run| run.ended(event.ts));
        }

        let Some(&first) = holders.first() else { return };

        self.split_failed(event, agent, first, id);
        self.name_page(first, id);
        self.tool_edited(event, first, id);
        self.check_landed(agent, id);
    }

    /// A failed call is not lost in a row of calls that worked: it has its own.
    fn split_failed(&mut self, event: &Event, agent: &str, i: usize, id: &str) {
        let Some(run) = self.run_at(i) else { return };
        let Some(call) = run.calls.iter().find(|call| call.id == id) else {
            return;
        };

        let denied = matches!(call.ended(), Ended::Denied(_));
        let merged = matches!(run.class.sort, Sort::Ran | Sort::Hidden);
        if !denied && (!merged || !call.ended().failed()) {
            return;
        }

        let class = Class {
            sort: Sort::Ran,
            same: id.to_string(),
        };

        if run.calls.len() > 1 {
            let own = self.new_run(agent, class, event.ts);

            self.take_call(i, own, id, true);
        } else if let Some(run) = self.run_mut(i) {
            run.class = class;
        }
    }

    /// The versions of 1 page share a row: the 1st one learns the page's id from its result.
    fn name_page(&mut self, i: usize, id: &str) {
        let Some(run) = self.run_at(i).filter(|run| run.class.sort == Sort::Published) else {
            return;
        };

        let page = run
            .calls
            .iter()
            .find(|call| call.id == id)
            .and_then(|call| crate::domain::outcome::page::page(call.logged()));

        if let Some((page, run)) = page.zip(self.run_mut(i)) {
            run.class.same = page.slug;
        }
    }

    /// An edit tool that worked, where git does not see it (a thread without effects).
    fn tool_edited(&mut self, event: &Event, i: usize, id: &str) {
        let landed = |call: &Call| call.id == id && matches!(call.output, Some((true, _)));
        let worked = self
            .run_at(i)
            .is_some_and(|run| run.class.sort == Sort::Edited && run.effect.is_none() && run.calls.iter().any(landed));

        if worked {
            self.edit_landed(Change {
                at: event.ts,
                call: id.to_string(),
            });
        }
    }

    /// The files changed: the checks before it say nothing about them now.
    pub(super) fn edit_landed(&mut self, change: Change) {
        let (own, older): (Vec<usize>, Vec<usize>) = std::mem::take(&mut self.fresh)
            .into_iter()
            .partition(|&i| self.run_at(i).is_some_and(|run| run.holds(&change.call)));

        self.fresh = own;
        self.change_runs(&older, |run| run.stale = true);
        self.house_stale(&older);
        self.last_edit = change;
    }

    fn change_runs(&mut self, at: &[usize], change: impl Fn(&mut Run)) {
        for &i in at {
            self.run_mut(i).into_iter().for_each(&change);
        }
    }

    /// Check call ID of AGENT ended: its row is fresh, or older than the last edit.
    fn check_landed(&mut self, agent: &str, id: &str) {
        for i in self.runs_with(agent, id) {
            self.check_row_landed(i, id);
        }
    }

    fn check_row_landed(&mut self, i: usize, id: &str) {
        let ended = |call: &&Call| call.id == id && !call.running();

        let Some(run) = self.run_at(i).filter(|run| run.class.sort == Sort::Checked) else {
            return;
        };
        let Some(call) = run.calls.iter().find(ended) else {
            return;
        };

        let stale = call.start < self.last_edit.at && call.id != self.last_edit.call;

        self.change_runs(&[i], |run| run.stale = stale);

        if !stale && !self.fresh.contains(&i) {
            self.fresh.push(i);
        }

        super::super::checks::record(self, i, id);
    }

    /// AGENT's turn is over: its calls without a result ended with it, HOW.
    pub(super) fn cut_calls(&mut self, agent: &str, how: &Ended, at: u64) {
        let from = self.items.len().saturating_sub(REACH);
        let mut open: Vec<usize> = self.open_of(agent).to_vec();

        open.extend(from..self.items.len());
        open.sort_unstable();
        open.dedup();
        open.retain(|&i| self.run_at(i).is_some_and(|run| run.agent == agent && run.running()));

        self.change_runs(&open, |run| run.cut(how, at));
    }

    /// AGENT stopped: its last check opens on its own while it is red.
    pub(super) fn open_red(&mut self, agent: &str) {
        let of = |i: &usize| self.run_at(*i).is_some_and(|run| run.agent == agent);
        let last = self.fresh.iter().copied().filter(of).max();

        let red = |i: &usize| {
            self.run_at(*i)
                .and_then(Run::last)
                .is_some_and(|call| call.ended().failed())
        };

        if let Some(i) = last.filter(red) {
            self.opened.push(i);
            self.change_runs(&[i], |run| run.auto = true);
        }
    }

    /// What opened on its own for AGENT closes: the work goes on.
    pub(super) fn close_red(&mut self, agent: &str) {
        let (mine, rest): (Vec<usize>, Vec<usize>) = std::mem::take(&mut self.opened)
            .into_iter()
            .partition(|&i| self.run_at(i).is_some_and(|run| run.agent == agent));

        self.opened = rest;

        self.change_runs(&mine, |run| run.auto = false);
    }

    /// The owner closed row KEY that had opened on its own. False: it had not.
    pub(crate) fn fold_auto(&mut self, key: usize) -> bool {
        let at = self
            .opened
            .iter()
            .position(|&i| self.run_at(i).is_some_and(|run| run.key == key));
        let Some(at) = at else { return false };
        let i = self.opened.remove(at);

        self.change_runs(&[i], |run| run.auto = false);

        true
    }
}
