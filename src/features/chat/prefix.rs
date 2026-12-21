//! The rows of the turns before the current one, kept between frames. A streamed chunk or a new
//! event changes only the current turn: the frame draws it on top of the last frame's rows of
//! the earlier turns (truncated there), never all of the history again. An earlier item changed
//! in place (`Thread::touched`), a new turn, width, look, fold, palette or agent color: the next
//! frame draws all.

use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};

use super::{Colors, Drawn, Fold, Item, Look, Open, Thread};

/// Where the earlier turns end in a drawn stream: its key, the lengths there, the draw's state.
pub(crate) struct Resume {
    key: u64,
    /// The item it stands before.
    at: usize,
    rows: usize,
    starts: usize,
    waves: usize,
    clocks: usize,
    state: State,
}

/// The state of a look's draw loop at the checkpoint.
#[derive(Clone)]
pub(super) enum State {
    /// The box open there.
    Bubbles(Option<Open>),
    /// The last agent, the minute of its last item.
    Lines(Option<String>, String),
}

/// The checkpoint of 1 draw: its key, the index of the current turn's 1st item (0: none).
#[derive(Clone, Copy)]
pub(super) struct Checkpoint {
    pub key: u64,
    pub at: usize,
    /// The lowest item changed in place since the last draw (`Thread::touched`).
    touched: usize,
}

impl Checkpoint {
    /// The checkpoint of THREAD drawn with these inputs: the last owner prompt or settled turn
    /// among the logged items (the live text and pending sends come after them).
    pub(super) fn of(
        thread: &Thread,
        look: Look,
        width: u16,
        colors: &Colors,
        roster: &[(String, String)],
        fold: &Fold,
    ) -> Self {
        let logged = thread.logged.min(thread.items.len());
        let at = thread.items[..logged]
            .iter()
            .rposition(|item| matches!(item, Item::Prompt { .. } | Item::Message(_) | Item::Settled { .. }))
            .unwrap_or(0);
        let mut hasher = DefaultHasher::new();
        let mut agents: Vec<_> = colors.iter().collect();
        let mut runs: Vec<_> = fold.runs.iter().collect();
        let mut thoughts: Vec<_> = fold.open_thoughts.iter().collect();

        agents.sort_by_key(|(name, _)| *name);
        let mut parts: Vec<_> = fold.parts.iter().collect();
        let mut steps: Vec<_> = fold.steps.iter().collect();

        runs.sort();
        parts.sort();
        steps.sort();
        thoughts.sort();
        (look, width, agents, roster).hash(&mut hasher);
        (
            runs,
            fold.all_runs,
            fold.thoughts,
            thoughts,
            fold.all_thoughts,
            parts,
            steps,
        )
            .hash(&mut hasher);
        (crate::ui::theme::pal(), crate::ui::markdown::marks_hash()).hash(&mut hasher);

        Checkpoint {
            key: hasher.finish(),
            at,
            // this draw sees the changes: the next one counts anew
            touched: thread.touched.replace(usize::MAX),
        }
    }

    /// PREVIOUS (the last frame's rows) cut back to its checkpoint (this one's or an earlier
    /// one: a new turn started since), with the draw's state and the item to go on from.
    /// None: 0 earlier turn, an item changed before it, or PREVIOUS was drawn with other inputs.
    pub(super) fn resume(self, mut previous: Drawn) -> Option<(Drawn, State, usize)> {
        let resume = previous.resume.take().filter(|resume| {
            resume.key == self.key && resume.at > 0 && resume.at <= self.at && self.touched >= resume.at
        })?;

        previous.rows.truncate(resume.rows);
        previous.starts.truncate(resume.starts);
        previous.waves.truncate(resume.waves);
        previous.clocks.truncate(resume.clocks);
        previous.hits.retain(|row, _| *row < resume.rows);
        previous.bodies.retain(|row, _| *row < resume.rows);
        let state = resume.state.clone();
        let from = resume.at;

        previous.resume = Some(resume);

        Some((previous, state, from))
    }

    /// Before item IDX: at the checkpoint, DRAWN keeps where it is (and STATE) for the next frame.
    pub(super) fn mark(self, idx: usize, drawn: &mut Drawn, state: impl FnOnce() -> State) {
        if idx != self.at || self.at == 0 {
            return;
        }

        drawn.resume = Some(Resume {
            key: self.key,
            at: self.at,
            rows: drawn.rows.len(),
            starts: drawn.starts.len(),
            waves: drawn.waves.len(),
            clocks: drawn.clocks.len(),
            state: state(),
        });
    }
}
