//! Which files of the owner's editors are an agent's now, and for how long, within the limits (`turns`).

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

use super::marks::{self, Text};
use super::turns::{Ask, Change, Held, MOST, Owner, Turn, Who, Why};

/// A question for the owner waits for a pause in their typing.
const PAUSE: Duration = Duration::from_secs(2);
/// How long a turn that ended stays in the bottom row.
const LINGER: Duration = Duration::from_secs(20);
/// A turn with 0 news for this long is not shown: its host is gone.
const GONE: Duration = Duration::from_mins(15);
/// A changed file is read again once the owner did not type for this long: it opens lists in the editor.
const STILL: Duration = Duration::from_millis(700);
/// An editor that could not read a file again is asked again after this.
const AGAIN: Duration = Duration::from_secs(1);
/// How long "locked" is bold after a key that went nowhere.
const BLINK: Duration = Duration::from_secs(1);

/// The file the owner sent the work from: free for the agents until the owner changes it.
#[derive(Debug)]
struct Free {
    file: PathBuf,
    modified: Option<SystemTime>,
}

/// A file changed on the disk that an editor still shows as it was, and when to tell the editor.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Stale {
    pub file: PathBuf,
    /// `file` is a directory: every open file in it that changed since then.
    pub since: Option<SystemTime>,
    /// When it changed: a reader that is done with this change is not done with a later one.
    changed: Instant,
    next: Instant,
}

#[derive(Debug, Default)]
pub(super) struct Locks {
    pub turns: Vec<Turn>,
    /// Running turns with 0 news for `GONE`: not shown, back with their next news.
    quiet: Vec<Turn>,
    stale: Vec<Stale>,
    /// The thread that times the locks runs.
    pub kept: bool,
    free: Option<Free>,
    typed: Option<Instant>,
    blink: Option<Instant>,
    /// The owner typed in the checkout of their last turn while it ran.
    beside: Vec<Who>,
}

impl Locks {
    pub(super) const fn new() -> Self {
        Self {
            turns: Vec::new(),
            quiet: Vec::new(),
            stale: Vec::new(),
            kept: false,
            free: None,
            typed: None,
            blink: None,
            beside: Vec::new(),
        }
    }

    pub(super) fn idle(&self) -> bool {
        self.turns.is_empty() && self.stale.is_empty()
    }

    /// A new turn of WHO in DIR.
    pub(super) fn started(&mut self, who: Who, dir: &Path, now: Instant) {
        self.turns.retain(|turn| turn.who != who);
        self.quiet.retain(|turn| turn.who != who);
        self.beside.retain(|other| *other != who);
        self.turns.push(Turn::new(who, dir, now));
    }

    /// WHO's running turn; one the window did not see start: new, in DIR.
    pub(super) fn turn(&mut self, who: &Who, dir: &Path, now: Instant) -> &mut Turn {
        let running = |turn: &Turn| turn.who == *who && turn.ended.is_none();

        self.wake(who);

        if !self.turns.iter().any(running) {
            self.started(who.clone(), dir, now);
        }

        let at = self.turns.iter().position(running).unwrap_or_default();
        let turn = &mut self.turns[at];

        turn.heard = now;

        turn
    }

    /// The running turn of WHO, if the window saw any of it.
    pub(super) fn seen(&mut self, who: &Who, now: Instant) -> Option<&mut Turn> {
        self.wake(who);

        let turn = self
            .turns
            .iter_mut()
            .find(|turn| turn.who == *who && turn.ended.is_none())?;

        turn.heard = now;
        Some(turn)
    }

    fn wake(&mut self, who: &Who) {
        self.turns.extend(self.quiet.extract_if(.., |turn| turn.who == *who));
    }

    /// Every locked file under DIR.
    pub(super) fn locked_in(&self, dir: &Path) -> Vec<PathBuf> {
        self.turns
            .iter()
            .flat_map(|turn| &turn.files)
            .filter(|held| held.locked() && held.file.starts_with(dir))
            .map(|held| held.file.clone())
            .collect()
    }

    /// WHO can go on with FILE without a look at the editor: it has it already.
    pub(super) fn has(&mut self, who: &Who, file: &Path, now: Instant) -> bool {
        let Some(turn) = self.seen(who, now) else { return false };
        let has = turn.files.iter_mut().find(|held| held.file == file && held.locked());

        if let Some(held) = has {
            held.done = None;
            turn.active = now;
            return true;
        }

        false
    }

    /// The last answer to WHO's ask for FILE, while it holds: asking an editor closes its completion list.
    pub(super) fn waits(&mut self, who: &Who, file: &Path, now: Instant) -> Option<Why> {
        let typed = self.typed;
        let held = self
            .seen(who, now)?
            .files
            .iter_mut()
            .find(|held| held.file == file && !held.granted)?;
        let ask = held.ask.as_mut()?;

        let changed = typed.is_some_and(|typed| typed > ask.looked);
        let typing = typed.is_some_and(|typed| now - typed < PAUSE / 2) && now - ask.looked < PAUSE * 2;

        // a list can close with a click, a half typed command with time: look again
        let unsure = ask.why == Why::Busy && now - ask.looked >= PAUSE;
        if changed && !typing || unsure {
            return None;
        }

        ask.seen = now;

        Some(ask.why)
    }

    /// WHO wants to change FILE, of which OWNER is known: Ok: it is locked for it now.
    pub(super) fn claim(&mut self, who: &Who, dir: &Path, file: &Path, owner: Owner, now: Instant) -> Result<(), Why> {
        if owner.unsaved == Some(true) {
            self.free.take_if(|free| free.file == file);
        }

        let free = self.is_free(file);
        let turn = self.turn(who, dir, now);
        let held = turn.held(file);

        let why = match owner.unsaved {
            None => Some(Why::Busy),
            Some(true) => Some(Why::Unsaved),
            Some(false) if held.granted => None,
            Some(false) if owner.here && !free => Some(Why::Here),
            Some(false) if held.used(now) >= MOST => Some(Why::Spent),
            Some(false) => None,
        };

        if let Some(why) = why {
            let since = held.ask.as_ref().map_or(now, |ask| ask.since);

            held.ask = Some(Ask {
                why,
                since,
                seen: now,
                looked: now,
            });

            return Err(why);
        }

        if std::mem::take(&mut held.granted) {
            held.used = Duration::ZERO;
        }

        held.ask = None;
        held.missed = false;
        held.done = None;
        held.since.get_or_insert(now);
        turn.active = now;

        Ok(())
    }

    /// FILE's TEXT on the disk as WHO gets it.
    pub(super) fn snapshot(&mut self, who: &Who, file: &Path, text: String, now: Instant) {
        if let Some(turn) = self.seen(who, now) {
            let held = turn.held(file);

            held.text = Some(Text::new(&text));
            held.before = text;
        }
    }

    /// WHO can have FILE with the cursor in it.
    pub(super) fn yields(&self, who: &Who, file: &Path) -> bool {
        let granted = |held: &Held| held.file == file && held.granted;

        self.is_free(file)
            || self
                .turns
                .iter()
                .any(|turn| turn.who == *who && turn.files.iter().any(granted))
    }

    fn is_free(&self, file: &Path) -> bool {
        self.free
            .as_ref()
            .is_some_and(|free| free.file == file && free.modified == modified(file))
    }

    /// FILE is free for the agents until the owner changes it.
    pub(super) fn hand_over(&mut self, file: &Path) {
        self.free = Some(Free {
            file: file.to_path_buf(),
            modified: modified(file),
        });
    }

    /// WHO changed FILE, whose text is AFTER now.
    pub(super) fn edited(&mut self, who: &Who, dir: &Path, file: &Path, after: String, now: Instant) {
        if let Some(free) = self.free.as_mut().filter(|free| free.file == file) {
            free.modified = modified(file);
        }

        let turn = self.turn(who, dir, now);

        turn.active = now;

        let held = turn.held(file);
        let edit = marks::changed(&held.before, &after);

        held.added += edit.added;
        held.removed += edit.removed;
        held.text = Some(Text::new(&after));
        held.before = after;

        held.change = Some(Change {
            at: now,
            first: edit.first,
            last: edit.last,
            fresh: true,
        });

        self.reread(file, now);
    }

    /// The editors read FILE again from NOW on.
    pub(super) fn reread(&mut self, file: &Path, now: Instant) {
        self.stale.retain(|stale| stale.file != file);

        self.stale.push(Stale {
            file: file.to_path_buf(),
            since: None,
            changed: now,
            next: now,
        });
    }

    /// Reads every file under ROOT again that changed since SINCE: a command writes files codehead does not hear of.
    pub(super) fn sweep(&mut self, root: &Path, since: SystemTime, now: Instant) {
        // a sweep that still waits looks back further
        let waits = self.stale.iter().find(|stale| stale.file == root);
        let earliest = waits
            .and_then(|stale| stale.since)
            .map_or(since, |earlier| earlier.min(since));

        self.reread(root, now);

        if let Some(stale) = self.stale.last_mut() {
            stale.since = Some(earliest);
        }
    }

    /// The files under ROOT that an editor still shows as they were.
    pub(super) fn stale_in(&self, root: &Path) -> Vec<Stale> {
        self.stale
            .iter()
            .filter(|stale| stale.file.starts_with(root))
            .cloned()
            .collect()
    }

    /// STALE is in the editor. A newer edit of the file stays to do.
    pub(super) fn fresh(&mut self, stale: &Stale) {
        self.stale
            .retain(|waits| waits.file != stale.file || waits.changed != stale.changed);
    }

    /// The files to read again at NOW, of those MINE is true for; each once more after `AGAIN`, until it is `fresh`.
    pub(super) fn due(&mut self, now: Instant, mine: impl Fn(&Path) -> bool) -> Vec<Stale> {
        let due = |stale: &&mut Stale| stale.next <= now && mine(&stale.file);

        self.stale
            .iter_mut()
            .filter(due)
            .map(|stale| {
                stale.next = now + AGAIN;
                stale.clone()
            })
            .collect()
    }

    /// The files of the editors that are gone: 0 to read again.
    pub(super) fn forget(&mut self, gone: impl Fn(&Path) -> bool) {
        self.stale.retain(|stale| !gone(&stale.file));
    }

    /// The owner did not type for a moment.
    pub(super) fn still(&self, now: Instant) -> bool {
        self.paused_for(STILL, now)
    }

    /// The files under ROOT an agent has, or left lines in the owner did not see yet.
    pub(super) fn marked(&self, root: &Path) -> Vec<(&Turn, &Held)> {
        let fresh = |held: &Held| held.change.as_ref().is_some_and(|change| change.fresh);

        self.turns
            .iter()
            .flat_map(|turn| turn.files.iter().map(move |held| (turn, held)))
            .filter(|(_, held)| held.file.starts_with(root) && (held.locked() || fresh(held)))
            .collect()
    }

    /// The files under ROOT an owner's key must not reach blindly: locked, or old in the editor.
    pub(super) fn guards(&self, root: &Path) -> bool {
        self.stale.iter().any(|stale| stale.file.starts_with(root)) || !self.locked_in(root).is_empty()
    }

    pub(super) fn runs(&mut self, who: &Who, what: String, now: Instant) {
        if let Some(turn) = self.seen(who, now) {
            turn.running.get_or_insert((now, what));
        }
    }

    pub(super) fn ran(&mut self, who: &Who, now: Instant) {
        if let Some(turn) = self.seen(who, now) {
            turn.running = None;
        }
    }

    /// WHO will not change FILE again in this turn.
    pub(super) fn done(&mut self, who: &Who, file: &Path, now: Instant) {
        if let Some(turn) = self.seen(who, now)
            && let Some(held) = turn.files.iter_mut().find(|held| held.file == file)
        {
            held.done = Some(now);
        }
    }

    /// WHO waits for the owner's answer: its files are the owner's meanwhile.
    pub(super) fn paused(&mut self, who: &Who, now: Instant) {
        if let Some(turn) = self.seen(who, now) {
            turn.open_all(now);
        }
    }

    /// The owner stopped the agents of THREAD.
    pub(super) fn stopped(&mut self, thread: &str) {
        let mine = |turn: &&mut Turn| turn.who.thread == thread && turn.ended.is_none();

        self.turns.iter_mut().filter(mine).for_each(|turn| turn.stopped = true);
    }

    pub(super) fn ended(&mut self, who: &Who, now: Instant) {
        let Some(turn) = self.seen(who, now) else { return };

        turn.open_all(now);
        turn.ended = Some(now);

        for held in &mut turn.files {
            held.missed |= held.ask.take().is_some();
        }
    }

    /// The limits; true: something changed on screen or in an editor.
    pub(super) fn tick(&mut self, now: Instant) -> bool {
        let before = self.turns.len();
        let opened = self
            .turns
            .iter_mut()
            .filter_map(|turn| turn.tick(now).then_some(()))
            .count()
            > 0;

        self.turns
            .retain(|turn| turn.ended.is_none_or(|ended| now - ended < LINGER));
        self.quiet
            .extend(self.turns.extract_if(.., |turn| now - turn.heard >= GONE));

        opened || self.turns.len() != before
    }

    /// The owner pressed a key in ROOT: the open question closes, the lines an agent left are seen.
    pub(super) fn pressed(&mut self, root: &Path, now: Instant) {
        let shown = self.paused_for(PAUSE, now);
        let files = self.turns.iter_mut().flat_map(|turn| &mut turn.files);

        for held in files.filter(|held| held.file.starts_with(root)) {
            let locked = held.locked();

            held.closed |= held.ask.is_some() && shown;

            held.change.iter_mut().for_each(|change| change.fresh &= locked);
        }

        let new = |turn: &&Turn| turn.ended.is_none() && turn.concerns(root) && !self.beside.contains(&turn.who);
        let beside: Vec<Who> = self.turns.iter().filter(new).map(|turn| turn.who.clone()).collect();

        self.beside.extend(beside);
        self.typed = Some(now);
    }

    /// The owner typed in WHO's checkout during its last turn.
    pub(super) fn typed_beside(&self, who: &Who) -> bool {
        self.beside.contains(who)
    }

    fn paused_for(&self, time: Duration, now: Instant) -> bool {
        self.typed.is_none_or(|typed| now - typed >= time)
    }

    /// The question that waits longest for a file in ROOT.
    pub(super) fn ask(&self, root: &Path) -> Option<(&Turn, &Held, &Ask)> {
        self.turns
            .iter()
            .flat_map(|turn| turn.files.iter().map(move |held| (turn, held)))
            .filter(|(_, held)| held.file.starts_with(root))
            .filter_map(|(turn, held)| held.ask.as_ref().map(|ask| (turn, held, ask)))
            .min_by_key(|(_, _, ask)| ask.since)
    }

    /// The same once it is time for its box: the owner paused, and did not close it before.
    pub(super) fn question(&self, root: &Path, now: Instant) -> Option<(&Turn, &Held, &Ask)> {
        self.answerable(root)
            .filter(|(_, held, _)| self.paused_for(PAUSE, now) && !held.closed)
    }

    /// The same if the owner's yes counts: an editor that gave no answer can hold unsaved text.
    pub(super) fn answerable(&self, root: &Path) -> Option<(&Turn, &Held, &Ask)> {
        self.ask(root).filter(|(_, _, ask)| ask.why != Why::Busy)
    }

    /// The owner's yes: WHO gets FILE at its next try.
    pub(super) fn grant(&mut self, who: &Who, file: &Path, now: Instant) {
        if let Some(turn) = self.seen(who, now) {
            turn.held(file).granted = true;
        }
    }

    /// The owner takes FILE back from every agent. False: it was not locked.
    pub(super) fn take_back(&mut self, file: &Path, now: Instant) -> bool {
        self.free.take_if(|free| free.file == file);

        self.turns
            .iter_mut()
            .flat_map(|turn| &mut turn.files)
            .filter(|held| held.file == file)
            .filter_map(|held| held.open(now).then_some(()))
            .count()
            > 0
    }

    /// A key went nowhere.
    pub(super) fn dropped(&mut self, now: Instant) {
        self.blink = Some(now);
    }

    pub(super) fn blinks(&self, now: Instant) -> bool {
        self.blink.is_some_and(|at| now - at < BLINK)
    }
}

fn modified(file: &Path) -> Option<SystemTime> {
    std::fs::metadata(file).and_then(|meta| meta.modified()).ok()
}

#[cfg(test)]
#[path = "code_locks_tests.rs"]
mod tests;
