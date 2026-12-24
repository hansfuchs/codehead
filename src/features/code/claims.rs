//! What this window does about news of the threads' hosts; lock order: `SESSIONS`, then `LOCKS`.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{Sender, channel};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use super::keyboard::Keyboard;
use super::locks::{Locks, Stale};
use super::neovim::{self, Sync};
use super::session::Session;
use super::turns::{Owner, Who, Why};
use crate::engine::editor_link::{Answer, Message, News};

/// The host waits 2 s for a window: the editor has a little less.
const ANSWER: Duration = Duration::from_millis(1800);
/// How exactly the limits of a lock are kept.
const STEP: Duration = Duration::from_millis(200);

static LOCKS: Mutex<Locks> = Mutex::new(Locks::new());

pub(super) fn locks() -> MutexGuard<'static, Locks> {
    LOCKS.lock().unwrap_or_else(PoisonError::into_inner)
}

/// What a Neovim has locked, as far as codehead knows.
#[derive(Debug, Default)]
pub(super) struct Told {
    files: Vec<PathBuf>,
    /// It did not answer: what it has locked can be anything.
    unsure: bool,
    /// A sync waits in its queue.
    queued: bool,
}

/// This window answers the hosts from now on.
pub(super) fn listen() {
    crate::engine::editor_link::listen(handle);
}

/// PATH as the disk names it; a file that is not there yet: in its real directory.
pub(super) fn real(path: &Path) -> PathBuf {
    let named = || Some(path.parent()?.canonicalize().ok()?.join(path.file_name()?));

    path.canonicalize()
        .ok()
        .or_else(named)
        .unwrap_or_else(|| path.to_path_buf())
}

/// The editor for FILE: of 2 checkouts inside each other, the inner one's.
fn editor_of<'all>(all: &'all [Session], file: &Path) -> Option<&'all Session> {
    all.iter()
        .filter(|session| session.answers() && file.starts_with(session.root()))
        .max_by_key(|session| session.root().as_os_str().len())
}

pub(super) fn handle(message: Message) -> Answer {
    let who = Who {
        thread: message.thread,
        agent: message.agent,
    };
    let now = Instant::now();

    match message.news {
        News::Claim { file } => return claim(&who, &real(&file)),
        News::Started { dir } => {
            let dir = real(&dir);

            if super::sessions()
                .iter()
                .any(|session| session.answers() && session.root() == dir)
            {
                locks().started(who, &dir, now);
            }
        }
        News::Edited { file } => edited(&who, &real(&file), now),
        News::Running { what } => locks().runs(&who, what, now),
        News::Ran => locks().ran(&who, now),
        News::Done { file } => locks().done(&who, &real(&file), now),
        News::Asks => locks().paused(&who, now),
        News::Ended => ended(&who, now),
    }

    keep(&mut locks());
    crate::infra::bus::changed();

    Answer::Free
}

fn claim(who: &Who, file: &Path) -> Answer {
    let now = Instant::now();

    let asked = {
        let all = super::sessions();
        let Some(session) = editor_of(&all, file) else {
            return Answer::Free;
        };
        if let Some(answer) = known(who, file, now) {
            return answer;
        }

        session.claim(who.clone(), file.to_path_buf())
    };

    // the job sees that nobody waits any more and opens the file again
    let answer = asked.recv_timeout(ANSWER).unwrap_or(Err(Why::Busy));

    crate::infra::bus::changed();

    answer.map_or_else(wait, |()| Answer::Locked)
}

fn wait(why: Why) -> Answer {
    Answer::Wait { why: why.told().into() }
}

fn known(who: &Who, file: &Path, now: Instant) -> Option<Answer> {
    let mut locks = locks();
    if locks.has(who, file, now) {
        return Some(Answer::Locked);
    }

    locks.waits(who, file, now).map(wait)
}

/// FILE of the checkout ROOT for WHO, OWNER being what the editor says.
fn lock(who: &Who, root: &Path, file: &Path, owner: Owner) -> Result<(), Why> {
    let text = std::fs::read_to_string(file).unwrap_or_default();
    let now = Instant::now();
    let mut locks = locks();
    let claimed = locks.claim(who, root, file, owner, now);

    if claimed.is_ok() {
        locks.snapshot(who, file, text, now);
    }

    keep(&mut locks);

    claimed
}

/// A file an agent wants, and who waits for the answer.
struct Wish {
    who: Who,
    root: PathBuf,
    file: PathBuf,
    answer: Sender<Result<(), Why>>,
}

impl Wish {
    /// The file as Helix names it.
    fn name(&self) -> &Path {
        self.file.strip_prefix(&self.root).unwrap_or(&self.file)
    }

    /// Locked, if the editor says about OWNER that it can be.
    fn decide(&self, owner: Owner) {
        let claimed = lock(&self.who, &self.root, &self.file, owner);

        // the host's call waits no more: the file is the owner's again
        if self.answer.send(claimed).is_err() && claimed.is_ok() {
            locks().take_back(&self.file, Instant::now());
        }
    }
}

impl Session {
    /// The checkout as the disk names it.
    pub(super) fn root(&self) -> &Path {
        &self.keyboard.root
    }

    /// Asks for FILE and locks it in 1 step of the editor's queue, so 0 key of the owner comes in between.
    fn claim(&self, who: Who, file: PathBuf) -> std::sync::mpsc::Receiver<Result<(), Why>> {
        let (answer, answered) = channel();
        let touched = self.touched;
        let wish = Wish {
            who,
            root: self.root().to_path_buf(),
            file,
            answer,
        };

        if self.neovim().is_some() {
            let told = self.told.clone();

            self.aside(move |socket| wish.decide(claim_neovim(socket, &told, &wish, touched)));
        } else if touched {
            self.run(move |keyboard| wish.decide(keyboard.owner(wish.name())));
        } else {
            // 0 key ever went in: 0 unsaved text. A file the owner only reads locks without a question
            wish.decide(Owner {
                unsaved: Some(false),
                here: false,
            });
        }

        answered
    }

    /// STALE, changed on the disk, into the editor: the owner's unsaved text always stays.
    fn refresh(&self, stale: Vec<Stale>) {
        if self.neovim().is_none() && stale.is_empty() {
            return;
        }

        if self.neovim().is_none() {
            self.refresh_helix(stale);
            return;
        }

        let mut told = told(&self.told);
        let same = !told.unsure && told.files == neovim_locks(self.root());
        if told.queued || same && stale.is_empty() {
            return;
        }

        told.queued = true;
        drop(told);

        let (keyboard, told) = (self.keyboard.clone(), self.told.clone());

        self.aside(move |socket| sync_neovim(socket, &keyboard, &told, &stale));
    }

    /// 1 read again at a time: a slow Helix never gets a line of them.
    fn refresh_helix(&self, stale: Vec<Stale>) {
        let known = self.told.clone();
        if std::mem::replace(&mut told(&known).queued, true) {
            return;
        }

        self.run(move |keyboard| {
            reread(keyboard, &stale);
            told(&known).queued = false;
        });
    }

    /// The editor has what codehead wants it to have.
    pub(super) fn settled(&self) -> bool {
        let told = told(&self.told);

        self.neovim().is_none() || !told.unsure && told.files == neovim_locks(self.root())
    }

    /// The owner takes the file with the cursor back; BYTES are the key for it, the editor's if 0 agent has the file.
    pub(super) fn take_back(&self, bytes: Vec<u8>) {
        let keyboard = self.keyboard.clone();
        let told = self.told.clone();

        self.aside(move |socket| take_back_neovim(socket, &keyboard, &told, bytes));
    }
}

fn take_back_neovim(socket: &Path, keyboard: &Keyboard, known: &Mutex<Told>, bytes: Vec<u8>) {
    let file = neovim::current(socket).map(|file| real(&file));

    if file.is_some_and(|file| locks().take_back(&file, Instant::now())) {
        sync_neovim(socket, keyboard, known, &[]);
    } else {
        keyboard.write(bytes);
    }
}

fn told(told: &Mutex<Told>) -> MutexGuard<'_, Told> {
    told.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The files under ROOT the owner can't type into: an agent's, and what Neovim has yet to read.
fn neovim_locks(root: &Path) -> Vec<PathBuf> {
    let locks = locks();
    let stale = locks.stale_in(root).into_iter().filter(|stale| stale.since.is_none());
    let mut files = locks.locked_in(root);

    files.extend(stale.map(|stale| stale.file));
    files.sort();
    files.dedup();

    files
}

/// What Neovim says about the file of WISH, locked there already if the owner can spare it.
fn claim_neovim(socket: &Path, known: &Mutex<Told>, wish: &Wish, touched: bool) -> Owner {
    let locked = neovim_locks(&wish.root);
    let yields = !touched || locks().yields(&wish.who, &wish.file);

    let synced = neovim::sync(
        socket,
        &Sync {
            locked: &locked,
            claim: Some(&wish.file),
            yields,
            check: false,
        },
    );

    let mut told = told(known);

    // the next look compares: a lock codehead refuses after all is undone there
    told.unsure = true;

    synced.map_or_else(Owner::default, |synced| synced.owner)
}

/// The locks as they are now, and every file STALE names as it is on the disk.
fn sync_neovim(socket: &Path, keyboard: &Keyboard, known: &Mutex<Told>, stale: &[Stale]) {
    let locked = neovim_locks(&keyboard.root);
    let check = !stale.is_empty();

    let sync = || {
        neovim::sync(
            socket,
            &Sync {
                locked: &locked,
                check,
                ..Sync::default()
            },
        )
    };

    let synced = if check { keyboard.read_under_veil(sync) } else { sync() };
    let mut told = told(known);

    told.queued = false;
    told.unsure = synced.is_none();
    told.files = locked;
    drop(told);

    if let Some(synced) = synced {
        read(stale, synced.kept.iter().map(PathBuf::from));
    }
}

/// STALE into the Helix of KEYBOARD; a list open in it: once more later.
pub(super) fn reread(keyboard: &Keyboard, stale: &[Stale]) {
    if let Some(kept) = keyboard.reload(stale) {
        read(stale, kept.into_iter());
    }
}

/// STALE is in the editor, except for the files KEPT, where the owner's text stays.
fn read(stale: &[Stale], kept: impl Iterator<Item = PathBuf>) {
    let mut locks = locks();

    for stale in stale {
        locks.fresh(stale);
    }

    drop(locks);

    for file in kept {
        let name = file.file_name().unwrap_or_default().to_string_lossy().to_string();

        *super::failed() = Some(format!("{name} changed on the disk · your text is kept"));
    }
}

fn edited(who: &Who, file: &Path, now: Instant) {
    let root = editor_of(&super::sessions(), file).map(|session| session.root().to_path_buf());
    let Some(root) = root else { return };

    // deleted, or 0 text: its lines are 0
    let text = std::fs::read_to_string(file).unwrap_or_default();

    locks().edited(who, &root, file, text, now);
}

fn ended(who: &Who, now: Instant) {
    let roots: Vec<PathBuf> = super::sessions()
        .iter()
        .filter(|session| session.answers())
        .map(|session| session.root().to_path_buf())
        .collect();
    let mut locks = locks();
    let Some(turn) = locks.seen(who, now) else { return };
    let since = turn.wall;
    let worked: Vec<PathBuf> = roots.into_iter().filter(|root| turn.concerns(root)).collect();

    locks.ended(who, now);

    for root in worked {
        locks.sweep(&root, since, now);
    }
}

/// The owner typed in an editor here while AGENT of THREAD had its last turn.
pub(crate) fn typed_beside(thread: &str, agent: &str) -> bool {
    locks().typed_beside(&Who {
        thread: thread.to_string(),
        agent: agent.to_string(),
    })
}

/// Files in DIR changed on the disk since SINCE: its editor shows them.
pub(crate) fn read_again(dir: &Path, since: std::time::SystemTime) {
    let root = super::with(dir, |session| session.answers().then(|| session.root().to_path_buf()));

    if let Some(root) = root.flatten() {
        let mut locks = locks();

        locks.sweep(&root, since, Instant::now());
        keep(&mut locks);
    }
}

/// The thread that keeps the limits runs while LOCKS has anything to keep.
fn keep(locks: &mut Locks) {
    if locks.kept || locks.idle() {
        return;
    }

    locks.kept = true;

    std::thread::spawn(|| {
        while step() {
            std::thread::sleep(STEP);
        }
    });
}

/// 1 look at the clock; false: 0 left to keep.
fn step() -> bool {
    let now = Instant::now();
    let all = super::sessions();
    let mut locks = locks();

    locks.tick(now);
    locks.forget(|file| !all.iter().any(|session| file.starts_with(session.root())));

    let still = locks.still(now);

    let due: Vec<(&Session, Vec<Stale>)> = all
        .iter()
        .filter(|session| session.answers())
        .map(|session| {
            let mine = |file: &Path| {
                let own = editor_of(&all, file).is_some_and(|editor| editor.root() == session.root());

                own && (still || session.neovim().is_some())
            };

            (session, locks.due(now, mine))
        })
        .collect();

    drop(locks);

    for (session, stale) in due {
        session.refresh(stale);
    }

    let settled = all.iter().all(Session::settled);
    let mut locks = self::locks();

    locks.kept = !locks.idle() || !settled;
    crate::infra::bus::changed();

    locks.kept
}

#[cfg(test)]
#[path = "code_claims_tests.rs"]
mod tests;
