use super::{Act, Card, Form, Instant, JobEnd, Out, PathBuf, Pending, ThreadList};
use crate::domain::naming::counted;
use crate::domain::threads::NotArchived;
use crate::engine::store::{Mark, MarkState};

impl ThreadList {
    /// The actions on the targets.
    pub(super) fn acts(&self) -> Vec<Act> {
        acts_thread_list(self)
    }
    pub(crate) fn run(&mut self, act: Act) -> Out {
        run_thread_list(self, act)
    }

    /// The yes to a question: its job starts. The thread in view went with it at once (tests): home.
    pub(super) fn confirm(&mut self) -> Out {
        let Some(pending) = self.job_state.pending.take() else {
            return Out::None;
        };

        start(pending.act, pending.ids, !pending.held.is_empty(), self);
        if self.take_home() { Out::Home } else { Out::None }
    }

    fn spawn_job(&mut self, status: &str, work: impl FnOnce() -> JobEnd + Send + 'static) {
        if self.inline {
            let end = work();

            self.finish(end);
            return;
        }

        let (tx, rx) = crate::infra::bus::channel();

        std::thread::spawn(move || {
            let _ = tx.send(work());
        });

        self.job_state.jobs.push(rx);
        self.job_state.status = Some((format!("{status}…"), false, Instant::now()));
    }
    pub(super) fn edit(&mut self, id: String, edit: crate::domain::threads::Edit) {
        edit_thread_list(self, id, edit);
    }
}
/// Delete thread ID: its row from the store (linked worktree or in place), `threads::remove`.
pub(super) fn delete(id: &str) -> Result<String, String> {
    let row = crate::domain::threads::row_of(id).ok_or_else(|| format!("no thread {id}"))?;
    let repo = row.repo.clone().unwrap_or_else(|| PathBuf::from(&row.path));
    let (lines, error) = crate::ui::worktree_preview::remove(&repo, &[row], &crate::engine::logs_dir());
    if let Some(error) = error {
        return Err(error);
    }

    let messages: Vec<String> = lines
        .iter()
        .skip(1)
        .map(|line| {
            line.spans
                .iter()
                .map(|span| span.content.as_ref())
                .collect::<String>()
                .trim()
                .to_string()
        })
        .collect();

    Ok(format!("deleted · {}", messages.join(" · ")))
}

fn run_act_unarchive(targets: &[Card], thread_list: &mut ThreadList) -> Out {
    let ids = targets
        .iter()
        .filter(|card| card.archived())
        .map(|card| card.id.clone())
        .collect();

    start(Act::Unarchive, ids, false, thread_list);
    Out::None
}

fn run_act_mark(act: Act, targets: &[Card], thread_list: &mut ThreadList) -> Out {
    let ids = targets
        .iter()
        .filter(|card| act.marks(card))
        .map(|card| card.id.clone())
        .collect();

    start(act, ids, false, thread_list);
    Out::None
}

fn run_act_edit(targets: &[Card], thread_list: &mut ThreadList) -> Out {
    thread_list.form = Form::open(&targets[0].id, &thread_list.cards, &thread_list.roster);

    if thread_list.form.is_none() {
        thread_list.job_state.status = Some(("thread gone".into(), true, Instant::now()));
    }

    Out::None
}

impl Act {
    /// A mark action: it sets `mark_state` (unmark: None).
    fn marking(self) -> bool {
        matches!(self, Act::MarkOpen | Act::MarkShipped | Act::Unmark)
    }

    fn mark_state(self) -> Option<MarkState> {
        match self {
            Act::MarkOpen => Some(MarkState::Open),
            Act::MarkShipped => Some(MarkState::Shipped),
            _ => None,
        }
    }

    /// The job's status while it runs.
    fn at_work(self) -> &'static str {
        match self {
            Act::Archive => "archiving",
            Act::Unarchive => "unarchiving",
            Act::MarkOpen | Act::MarkShipped | Act::Unmark => "marking",
            _ => "deleting",
        }
    }

    /// The job's result on several threads: `3 threads <done>`.
    fn done(self) -> &'static str {
        match self {
            Act::Archive => "archived",
            Act::Unarchive => "unarchived",
            Act::MarkOpen => "marked open",
            Act::MarkShipped => "marked shipped",
            Act::Unmark => "unmarked",
            _ => "deleted",
        }
    }

    /// CARD is a target of the mark action: not archived, and the action changes its section or its mark.
    fn marks(self, card: &Card) -> bool {
        if card.archived() {
            return false;
        }

        match self {
            Act::MarkOpen => ThreadList::section(card) != 0,
            Act::MarkShipped => !card.agents.busy && ThreadList::section(card) != 2,
            Act::Unmark => card.mark.is_some(),
            _ => false,
        }
    }

    fn run_on(self, id: &str, anyway: bool) -> Result<String, NotArchived> {
        match self {
            Act::Archive => crate::domain::threads::archive(id, anyway),
            Act::MarkOpen | Act::MarkShipped | Act::Unmark => Ok(crate::domain::threads::mark(id, self.mark_state())?),
            Act::Unarchive => Ok(crate::domain::threads::unarchive(id)?),
            Act::Delete if anyway => Ok(delete(id)?),
            Act::Delete => match crate::domain::threads::delete_risks(id)? {
                risks if risks.is_empty() => Ok(delete(id)?),
                risks => Err(NotArchived::Held(risks)),
            },
            _ => Ok(String::new()),
        }
    }
}

/// Shows the cards as the job on IDS leaves them, before its end.
fn show_at_once(act: Act, ids: &[String], thread_list: &mut ThreadList) {
    let mut cards = thread_list.cards.clone();

    if act.marking() {
        let at = crate::engine::now_ms();

        for card in cards.iter_mut().filter(|card| ids.contains(&card.id)) {
            card.mark = act.mark_state().map(|state| Mark { state, at });
        }
    } else {
        let to = match act {
            Act::Archive => Some("archived".to_string()),
            Act::Unarchive => Some("open".to_string()),
            _ => None,
        };

        for id in ids {
            thread_list.job_state.moved.insert(id.clone(), to.clone());
        }
    }

    thread_list.set_cards(cards);
}

/// ACT on IDS, off the UI thread (tests: at once). ANYWAY: an archive or delete of work at risk, confirmed.
fn start(act: Act, ids: Vec<String>, anyway: bool, thread_list: &mut ThreadList) {
    thread_list.sel.clear();
    show_at_once(act, &ids, thread_list);

    // the next list (menu closed, opened again) starts from the moved cards too
    crate::infra::background::save("cards", &thread_list.cards);

    let here = thread_list.here.clone();

    let work = move || {
        let mut home = false;
        let mut ok = Vec::new();
        let mut errs = Vec::new();
        let mut held = Vec::new();

        for id in &ids {
            let result = act.run_on(id, anyway);

            home |= result.is_ok() && matches!(act, Act::Archive | Act::Delete) && here.as_ref() == Some(id);

            match result {
                Ok(message) => ok.push(message),
                Err(NotArchived::Held(risks)) => held.push((id.clone(), risks)),
                Err(NotArchived::Failed(error)) => errs.push(error),
            }
        }

        JobEnd {
            act,
            home,
            text: job_text(act, ids.len(), &ok, &errs, held.len()),
            err: !errs.is_empty(),
            held,
        }
    };

    thread_list.spawn_job(act.at_work(), work);
}

/// The status of a job on COUNT threads: OK its messages, ERRS its failures, HELD threads it held.
fn job_text(act: Act, count: usize, ok: &[String], errs: &[String], held: usize) -> String {
    let verb = act.done();

    let text = match (ok.len(), errs.first()) {
        (1, None) if count == 1 => ok[0].clone(),
        (0, None) => String::new(),
        (done, None) => format!("{} {verb}", counted(done, "thread")),
        (0, Some(error)) => error.clone(),
        (done, Some(error)) => format!("{} {verb} · {} failed: {error}", counted(done, "thread"), errs.len()),
    };

    match held {
        0 => text,
        _ if text.is_empty() => format!("{held} held: work at risk"),
        _ => format!("{text} · {held} held: work at risk"),
    }
}

fn run_thread_list(state: &mut ThreadList, act: Act) -> Out {
    state.job_state.actions = None;
    let targets = state.targets();
    if targets.is_empty() || !state.acts().contains(&act) {
        return Out::None;
    }

    match act {
        // the card under the cursor: the picks are for the actions on several threads
        Act::Open => state
            .current()
            .map_or(Out::None, |card| Out::Open(Box::new(card.clone()))),
        Act::Edit => run_act_edit(&targets, state),
        Act::Unarchive => run_act_unarchive(&targets, state),
        Act::MarkOpen | Act::MarkShipped | Act::Unmark => run_act_mark(act, &targets, state),
        Act::Archive => {
            let ids = targets
                .iter()
                .filter(|card| !card.archived())
                .map(|card| card.id.clone())
                .collect();

            state.job_state.pending = Some(Pending {
                act,
                ids,
                held: Vec::new(),
            });
            Out::None
        }
        Act::Delete => {
            state.job_state.pending = Some(Pending {
                act,
                ids: targets.iter().map(|card| card.id.clone()).collect(),
                held: Vec::new(),
            });
            Out::None
        }
    }
}

fn acts_thread_list(state: &ThreadList) -> Vec<Act> {
    let targets = state.targets();
    if targets.is_empty() {
        return Vec::new();
    }

    let mut acts = Vec::new();

    if state.current().is_some() {
        acts.push(Act::Open);
    }

    if targets.iter().any(|card| !card.archived()) {
        acts.push(Act::Archive);
    }

    if targets.iter().any(Card::archived) {
        acts.push(Act::Unarchive);
    }

    acts.extend(
        [Act::MarkOpen, Act::MarkShipped, Act::Unmark]
            .into_iter()
            .filter(|act| targets.iter().any(|card| act.marks(card))),
    );

    if targets.len() == 1 {
        acts.push(Act::Edit);
    }

    acts.push(Act::Delete);

    acts
}

fn edit_thread_list(state: &mut ThreadList, id: String, edit: crate::domain::threads::Edit) {
    state.spawn_job("saving", move || {
        let (text, err) = match crate::domain::threads::edit(&id, &edit) {
            Ok(message) => (message, false),
            Err(error) => (error, true),
        };

        JobEnd {
            act: Act::Edit,
            home: false,
            text,
            err,
            held: Vec::new(),
        }
    });
}

#[cfg(test)]
#[path = "thread_list_marks_tests.rs"]
mod tests;
