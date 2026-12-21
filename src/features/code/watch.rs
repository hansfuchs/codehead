//! The live view: a 2nd editor over the owner's own, that opens each file an agent edits at the
//! edited line. The owner's editor runs on under it, their cursor where it was.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers, MouseEvent, MouseEventKind};
use ratatui::layout::Rect;

use super::claims::{locks, real};
use super::editors;
use super::helix::ANSWER;
use super::keyboard::Keyboard;
use super::locks::Locks;
use super::remote::{self, WAIT, evaluate};
use super::row::Live;
use super::session::Session;
use super::{helix_theme, neovim, repo_config};

/// The least time at 1 place: shorter, nobody reads it.
const PLACE: Duration = Duration::from_secs(1);
/// The view goes on this long after the owner's wheel.
const WHEEL: Duration = Duration::from_secs(3);
/// More places than this wait: on to the newest.
const QUEUE: usize = 5;
/// 1 esc stops the agent after this; a 2nd one within it goes back instead.
const TWICE: Duration = Duration::from_millis(500);
/// How long the view waits for the 1st agent.
const PATIENCE: Duration = Duration::from_mins(1);

/// The edit on show.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Shown {
    thread: String,
    file: PathBuf,
    line: u32,
    edit: Instant,
}

pub(super) struct Watch {
    editor: Option<Box<Session>>,
    since: Instant,
    /// An agent worked here since then.
    met: bool,
    shown: Option<(Shown, Instant)>,
    wheel: Option<Instant>,
    /// The last esc and what takes it back.
    esc: Option<(Instant, Arc<AtomicBool>)>,
    /// The owner's editor opens the place on show: the view covers it until this is true.
    opened: Option<Arc<AtomicBool>>,
}

impl Drop for Watch {
    fn drop(&mut self) {
        if let Some(editor) = self.editor.take() {
            editor.stop(false);
        }
    }
}

/// What is left to do with a key of the owner's.
pub(super) enum Left {
    Nothing,
    /// It is the editor's.
    Key,
    /// It closed the view: the editor's only as text.
    First,
}

impl Watch {
    fn new(now: Instant) -> Self {
        Self {
            editor: None,
            since: now,
            met: false,
            shown: None,
            wheel: None,
            esc: None,
            opened: None,
        }
    }

    /// The editor on show; None: it has 0 place yet.
    pub(super) fn visible(&self) -> Option<&Session> {
        self.editor.as_deref().filter(|editor| editor.keyboard.version() > 0)
    }

    /// It has the owner's keys and follows the agents.
    fn takes_keys(&self) -> bool {
        self.opened.is_none() && self.visible().is_some()
    }

    fn over(&mut self, locks: &Locks, root: &Path, now: Instant) -> bool {
        if let Some(editor) = &self.editor {
            return editor.exited();
        }

        let runs = runs(locks, root);

        self.met |= runs;
        !runs && (self.met || now - self.since >= PATIENCE)
    }

    /// The edit to show from NOW on.
    fn next(&self, locks: &Locks, root: &Path, now: Instant) -> Option<Shown> {
        let early = |since: Option<Instant>, wait: Duration| since.is_some_and(|since| now - since < wait);
        if early(self.shown.as_ref().map(|(_, at)| *at), PLACE) || early(self.wheel, WHEEL) {
            return None;
        }

        let last = self.shown.as_ref().map_or(self.since, |(shown, _)| shown.edit);

        let mut waiting: Vec<Shown> = locks
            .turns
            .iter()
            .flat_map(|turn| turn.files.iter().map(move |held| (turn, held)))
            .filter(|(_, held)| held.file.starts_with(root))
            .filter_map(|(turn, held)| {
                let change = held.change.as_ref().filter(|change| change.at > last)?;

                Some(Shown {
                    thread: turn.who.thread.clone(),
                    file: held.file.clone(),
                    line: change.first,
                    edit: change.at,
                })
            })
            .collect();

        waiting.sort_by_key(|place| place.edit);

        if waiting.len() > QUEUE {
            return waiting.pop();
        }

        waiting.into_iter().next()
    }
}

/// An agent works in ROOT.
fn runs(locks: &Locks, root: &Path) -> bool {
    locks
        .turns
        .iter()
        .any(|turn| turn.ended.is_none() && turn.concerns(root))
}

impl Session {
    /// The live view, as the row names it.
    pub(super) fn live(&self) -> Live {
        match &self.watch {
            Some(watch) if watch.takes_keys() => Live::Shows,
            Some(watch) if watch.opened.is_none() => Live::Waits,
            _ => Live::Off,
        }
    }

    /// The owner sent work off from this editor, the cursor in FILE (from the checkout on): the agents may
    /// have that file, their edits show here.
    pub(crate) fn watch_from(&mut self, file: Option<&str>) {
        if !self.answers() {
            return;
        }

        if let Some(file) = file {
            locks().hand_over(&real(&self.root().join(file)));
        }

        self.watch = Some(Watch::new(Instant::now()));
    }

    /// The live view at the next edit, in an editor of AREA's size.
    pub(super) fn follow(&mut self, area: Rect, now: Instant) {
        self.watch = self.watch.take().and_then(|watch| self.next_place(watch, area, now));
    }

    fn next_place(&self, mut watch: Watch, area: Rect, now: Instant) -> Option<Watch> {
        if let Some(opened) = &watch.opened {
            return (!opened.load(Ordering::Relaxed)).then_some(watch);
        }

        let locks = locks();
        if watch.over(&locks, self.root(), now) {
            return None;
        }

        let next = watch.next(&locks, self.root(), now);

        drop(locks);

        let Some(next) = next else { return Some(watch) };

        if watch.editor.is_none() {
            watch.editor = self.second(area).map(Box::new);
        }

        // 0 live view here (the repo's config waits for a yes): the row still says what happens
        watch.editor.as_ref()?.show(&next);
        watch.shown = Some((next, now));

        Some(watch)
    }

    /// The same editor once more, for files only: 0 language servers, 0 traces.
    fn second(&self, area: Rect) -> Option<Self> {
        let mut editor = repo_config::check(&self.dir, self.editor.clone()).ok()?;

        if let Some(old) = self.neovim() {
            let own = editors::socket_path("live", &self.dir)?;
            let quiet = ["-n", "-i", "NONE", "--cmd", "lua vim.lsp.start = function() end"];

            swap(&mut editor.argv, &old, &own);
            editor.argv.extend(quiet.map(str::to_string));
            editor.socket = Some(own);
        } else {
            let (own, live) = helix_theme::live_config()?;

            swap(&mut editor.argv, &own, &live);
        }

        Self::start(&self.dir, editor, area.width, area.height).ok()
    }

    /// PLACE as it is on the disk, on screen at once.
    fn show(&self, place: &Shown) {
        let Shown { file, line, .. } = place.clone();

        if self.neovim().is_none() {
            self.run(move |keyboard| show_in_helix(keyboard, &file, line));
            return;
        }

        let keyboard = self.keyboard.clone();
        let expression = format!(
            "[execute('silent! checktime'), {}]",
            editors::open_expression(&file, line)
        );

        self.aside(move |socket| {
            let _ = keyboard.read_under_veil(|| answers_soon(socket).then(|| evaluate(socket, &expression, WAIT)));
        });
    }

    /// KEY of the owner's, as far as the live view is concerned.
    pub(super) fn watch_key(&mut self, key: &KeyEvent) -> Left {
        if key.code == KeyCode::Char('w') && key.modifiers == KeyModifiers::ALT {
            return self.toggle_watch();
        }

        let Some(watch) = &mut self.watch else { return Left::Key };

        if !watch.takes_keys() {
            // esc types nothing: the owner still waits
            self.watch.take_if(|_| key.code != KeyCode::Esc);
            return Left::Key;
        }

        match key.code {
            KeyCode::Esc => {
                self.watch.take_if(|watch| !watch.stop(Instant::now()));
                Left::Nothing
            }
            KeyCode::Enter if key.modifiers.is_empty() => {
                self.open_shown();
                Left::Nothing
            }
            _ => {
                self.watch = None;
                Left::First
            }
        }
    }

    /// The place on show in the owner's own editor; the view stays up until it is there.
    fn open_shown(&mut self) {
        let Some(mut watch) = self.watch.take() else { return };
        let Some((place, _)) = watch.shown.take() else { return };
        let name = format!("{}:{}", super::row::name(&place.file), place.line);
        let opened = Arc::new(AtomicBool::new(false));
        let done = opened.clone();

        let opens = remote::open_then(self, &place.file, place.line, &name, move || {
            done.store(true, Ordering::Relaxed);
            crate::infra::bus::changed();
        });

        if opens {
            watch.opened = Some(opened);
            self.watch = Some(watch);
        }
    }

    /// alt+w; 0 agent works here: the key is the editor's.
    fn toggle_watch(&mut self) -> Left {
        if self.watch.take().is_some() {
            return Left::Nothing;
        }

        if !self.answers() || !runs(&locks(), self.root()) {
            return Left::Key;
        }

        self.watch = Some(Watch::new(Instant::now()));

        if self.neovim().is_some() {
            self.aside(|socket| spare(neovim::current(socket)));
        } else {
            self.run(|keyboard| spare(keyboard.veiled(|| helix_file(keyboard))));
        }

        Left::Nothing
    }

    /// EVENT in AREA, the editor's; true: the live view took it.
    pub(super) fn watch_mouse(&mut self, event: MouseEvent, area: Rect) -> bool {
        let wheel = matches!(event.kind, MouseEventKind::ScrollUp | MouseEventKind::ScrollDown);
        let press = matches!(event.kind, MouseEventKind::Down(_));
        let Some(watch) = &mut self.watch else { return false };

        if !watch.takes_keys() {
            self.watch.take_if(|_| wheel || press);
            return false;
        }

        if let Some(editor) = watch.editor.as_mut().filter(|_| wheel) {
            editor.mouse(event, area);
            watch.wheel = Some(Instant::now());
        }

        true
    }
}

impl Watch {
    /// Esc at NOW: the agent on show stops in a moment. False: the owner wants back (0 agent left
    /// to stop, the 2nd esc).
    fn stop(&mut self, now: Instant) -> bool {
        if let Some((_, taken_back)) = self.esc.take().filter(|(at, _)| now - *at < TWICE) {
            taken_back.store(true, Ordering::Relaxed);
            return false;
        }

        let Some((place, _)) = &self.shown else { return false };
        let thread = place.thread.clone();
        if !works(&locks(), &thread) {
            return false;
        }

        let taken_back = Arc::new(AtomicBool::new(false));

        self.esc = Some((now, taken_back.clone()));

        std::thread::spawn(move || interrupt(&thread, &taken_back));

        true
    }
}

/// An agent of THREAD still works.
fn works(locks: &Locks, thread: &str) -> bool {
    locks
        .turns
        .iter()
        .any(|turn| turn.who.thread == thread && turn.ended.is_none())
}

fn helix_file(keyboard: &Keyboard) -> Option<PathBuf> {
    Some(keyboard.root.join(keyboard.here(ANSWER)?.file?))
}

/// FILE, the one with the owner's cursor, is free for the agents they watch.
fn spare(file: Option<PathBuf>) {
    if let Some(file) = file {
        locks().hand_over(&real(&file));
    }
}

/// The path NEW in ARGV where OLD was.
fn swap(argv: &mut [String], old: &Path, new: &Path) {
    for word in argv.iter_mut().filter(|word| Path::new(word) == old) {
        *word = new.display().to_string();
    }
}

fn show_in_helix(keyboard: &Keyboard, file: &Path, line: u32) {
    keyboard.veiled(|| {
        if keyboard.open(file, line).is_ok() {
            // its answer proves that Helix drew the file
            keyboard.here(ANSWER);
            keyboard.mark_read();
        }
    });
}

/// The agents of THREAD stop, unless the owner takes it back in time.
fn interrupt(thread: &str, taken_back: &AtomicBool) {
    std::thread::sleep(TWICE);

    if taken_back.load(Ordering::Relaxed) {
        return;
    }

    locks().stopped(thread);

    if let Err(error) = crate::engine::client::send(thread, &serde_json::json!({"op": "interrupt"})) {
        *super::failed() = Some(format!("the agent was not stopped: {error}"));
    }

    crate::infra::bus::changed();
}

/// The Neovim behind SOCKET is up.
fn answers_soon(socket: &Path) -> bool {
    let started = Instant::now();

    while evaluate(socket, "1", WAIT).is_err() {
        if started.elapsed() >= WAIT {
            return false;
        }

        std::thread::sleep(Duration::from_millis(50));
    }

    true
}

#[cfg(test)]
#[path = "code_watch_tests.rs"]
mod tests;
