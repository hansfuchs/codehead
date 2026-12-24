//! The rows of an agent's work, 1 kind of outcome per file.

mod body;
mod checked;
mod ci;
mod delegated;
mod diff;
mod edited;
mod git;
mod house;
mod json;
mod message;
mod pace;
mod prose;
mod published;
mod row;
mod shell;
mod steps;
mod trail;
mod tried;
mod web;

use ratatui::text::Span;

use super::{Drawn, Fold, Hit, Item, Run, Thoughts, Thread, run_thought_rows};
use crate::domain::outcome::Sort;
use crate::domain::outcome::ended::Ended;
use body::Body;
pub(super) use delegated::draw_sub;
pub(crate) use git::COMMIT;
pub(super) use house::draw_house;
pub(crate) use message::Message;
pub(super) use message::draw as draw_message;
use row::Closed;
pub(crate) use row::TIME;
pub(crate) use row::clock_text;

/// Items around a row that can belong to its stretch.
const AROUND: usize = 64;

/// A running time: the view draws it anew each second.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Clock {
    pub row: usize,
    /// The column behind its last one.
    pub end: usize,
    /// The run (in items) it belongs to.
    pub item: usize,
    /// When the row's facts change (epoch ms; 0: never): it is drawn again then.
    pub stale_at: u64,
}

/// Where a section is drawn: its thread, what is open, its box.
pub(super) struct Site<'fold> {
    pub thread: &'fold Thread,
    pub fold: &'fold Fold<'fold>,
    /// Its index in the items of the thread.
    pub item: usize,
    /// Columns of a row, the margin included.
    pub width: usize,
    /// The bar of the agent, in front of every row.
    pub margin: Vec<Span<'static>>,
}

impl Site<'_> {
    fn margin_width(&self) -> usize {
        self.margin.iter().map(Span::width).sum()
    }

    /// RUN has a call without a result, and its agent is at work.
    fn running(&self, run: &Run) -> bool {
        run.running() && self.thread.busy.contains(&run.agent)
    }

    /// The row of SORT between the same 2 messages as RUN.
    fn beside(&self, run: &Run, sort: Sort) -> Option<&Run> {
        let from = self.item.saturating_sub(AROUND);

        self.thread
            .items
            .iter()
            .skip(from)
            .take(2 * AROUND)
            .filter_map(|item| match item {
                Item::Run(other) => Some(other),
                _ => None,
            })
            .find(|other| {
                other.agent == run.agent
                    && other.stretch == run.stretch
                    && other.class.sort == sort
                    && other.key != run.key
                    && !other.hidden()
            })
    }

    /// What the agent read before it made the edits of RUN.
    fn looked_before(&self, run: &Run) -> Option<&Run> {
        self.beside(run, Sort::Looked)
    }
}

/// RUN draws 0 rows: bookkeeping, or looking around that the edited row tells about.
pub(super) fn is_silent(thread: &Thread, fold: &Fold<'_>, item: usize, run: &Run) -> bool {
    let site = Site {
        thread,
        fold,
        item,
        width: 0,
        margin: Vec::new(),
    };

    run.hidden() || run.class.sort == Sort::Looked && site.beside(run, Sort::Edited).is_some()
}

/// ITEM draws 0 rows: only hidden thoughts, a run that another row tells.
pub(super) fn draws_nothing(thread: &Thread, fold: &Fold<'_>, idx: usize, item: &Item) -> bool {
    match item {
        Item::Text { text, thoughts, .. } => {
            text.trim().is_empty() && (thoughts.is_empty() || fold.thoughts == Thoughts::Hidden)
        }
        Item::Run(run) => is_silent(thread, fold, idx, run),
        _ => false,
    }
}

/// The item before ITEM that draws rows is a run too: they stand as 1 list.
pub(super) fn follows_run(thread: &Thread, fold: &Fold<'_>, item: usize) -> bool {
    let quiet = |i: usize, item: &Item| draws_nothing(thread, fold, i, item);

    let before = (0..item)
        .rev()
        .map(|i| (i, &thread.items[i]))
        .find(|(i, item)| !quiet(*i, item));

    matches!(before, Some((_, Item::Run(_))))
}

/// The item before ITEM is a message between agents too: they stand as 1 list.
pub(super) fn follows_message(thread: &Thread, item: usize) -> bool {
    item > 0 && matches!(thread.items[item - 1], Item::Message(_))
}

/// The row of RUN, and what is open under it.
pub(super) fn draw(site: &Site<'_>, drawn: &mut Drawn, run: &Run) {
    let open = site.fold.run(run.key) || run.auto;
    let mut row = closed(site, run);

    row.time = clock_text(run.millis(crate::engine::now_ms()));

    if site.running(run) {
        let pace = pace::of(site, run);

        if let Some((fact, _)) = &pace {
            row = row.fact(fact.clone());
        }

        drawn.clocks.push(Clock {
            row: drawn.rows.len(),
            end: site.width,
            item: site.item,
            stale_at: pace.map_or(0, |(_, at)| at),
        });
    }

    drawn.hits.insert(drawn.rows.len(), Hit::Run(run.key));
    drawn.rows.push(row.row(&site.margin, site.width, open));

    if site.fold.thoughts == Thoughts::Open {
        thoughts(site, drawn, run);
    }

    if !open {
        return;
    }

    let mut body = Body::new(site, run.key);

    body.gap();

    if site.fold.steps.contains(&run.key) {
        steps::body(run, &mut body);
    } else {
        open_body(site, run, &mut body);
    }

    body.trim();
    body.finish(drawn);
}

/// The thoughts of RUN under its row: the owner shows every thought.
fn thoughts(site: &Site<'_>, drawn: &mut Drawn, run: &Run) {
    let bar = [site.margin.clone(), vec![Span::raw("  ")]].concat();
    let at = drawn.rows.len();

    for before in 0..=run.calls.len() {
        run_thought_rows(drawn, &run.thoughts, before, site.width, &bar);
    }

    drawn.body(at, Hit::Run(run.key));
}

/// All that RUN tried was denied.
fn denied(run: &Run) -> bool {
    !run.calls.is_empty() && run.calls.iter().all(|call| matches!(call.ended(), Ended::Denied(_)))
}

fn closed(site: &Site<'_>, run: &Run) -> Closed {
    if denied(run) {
        return shell::denied(run);
    }

    match run.class.sort {
        Sort::Edited => edited::closed(site, run),
        Sort::Checked => checked::closed(site, run),
        Sort::Tried => tried::closed(site, run),
        Sort::Looked => trail::closed(site, run),
        Sort::Web => web::closed(site, run),
        Sort::Committed | Sort::Took => git::closed(site, run),
        Sort::Published => published::closed(site, run),
        Sort::Ci => ci::closed(site, run),
        Sort::Delegated => delegated::closed(site, run),
        Sort::Ran | Sort::Hidden => shell::closed(site, run),
    }
}

fn open_body(site: &Site<'_>, run: &Run, body: &mut Body<'_, '_>) {
    match run.class.sort {
        _ if denied(run) => steps::body(run, body),
        Sort::Edited => edited::body(site, run, body),
        Sort::Checked => checked::body(site, run, body),
        Sort::Tried => tried::body(site, run, body),
        Sort::Looked => trail::body(site, run, body),
        Sort::Web => web::body(site, run, body),
        Sort::Committed | Sort::Took => git::body(run, body),
        Sort::Published => published::body(run, body),
        Sort::Ci => ci::body(site, run, body),
        Sort::Delegated => delegated::body(site, run, body),
        Sort::Ran | Sort::Hidden => shell::body(run, body),
    }
}
