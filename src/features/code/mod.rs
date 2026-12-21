//! The code tab's editor: a terminal editor (Helix, Neovim, the owner's command) hosted in
//! a pseudo terminal, 1 per checkout. The sessions live for the process, not the view: switching
//! threads and back keeps the editor, its undo, its open files.

mod beside;
mod claims;
#[cfg(test)]
mod code_real_editor_tests;
#[cfg(test)]
mod code_trial_tests;
mod context;
mod editors;
mod grid_draw;
mod guard;
mod helix;
mod helix_theme;
mod key_bytes;
mod keyboard;
mod locks;
mod marks;
mod mouse_bytes;
mod neovim;
mod overlay;
mod private_keys;
mod remote;
mod repo_config;
mod row;
mod session;
mod turns;
mod typed;
mod watch;

use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

pub(crate) use beside::{SHEET_ROWS, beside};
pub(crate) use claims::{read_again, typed_beside};
pub(crate) use context::{Known, Place};
pub(crate) use editors::{Editor, Open, configured, no_remote};
pub(crate) use remote::open as remote_open;
pub(crate) use repo_config::Blocked;
pub(crate) use session::Session;

use ratatui::crossterm::event::{Event, KeyCode, KeyEvent, KeyModifiers};

/// The tab (1-TABS) KEY picks: alt+1-TABS, F1-TABS. Codehead keeps them while an editor has the
/// keys: alt+1 / F1 opens what is beside the editor, the others switch tabs.
pub(crate) fn tab_key(key: &KeyEvent, tabs: usize) -> Option<usize> {
    let number = match key.code {
        KeyCode::F(number) if key.modifiers.is_empty() => usize::from(number),
        KeyCode::Char(digit) if key.modifiers == KeyModifiers::ALT => digit.to_digit(10)? as usize,
        _ => return None,
    };

    (1..=tabs).contains(&number).then_some(number)
}

/// A key codehead keeps while an editor has the keys, as on every other tab: alt+1-TABS and
/// F1-TABS, the sidebar's (ctrl+p too while the owner set none), the quick modal's, the
/// notifications' as an alt chord (ctrl+n: the editor's completion). Every other key is the
/// editor's: esc, tab, ctrl+c too.
pub(crate) fn host_key(key: &KeyEvent, tabs: usize) -> bool {
    let chord = match key.code {
        KeyCode::F(_) => true,
        KeyCode::Char(_) => !key.modifiers.difference(KeyModifiers::SHIFT).is_empty(),
        _ => false,
    };
    if !chord {
        return false;
    }

    let notifications =
        key.modifiers.contains(KeyModifiers::ALT) && crate::infra::config::notifications_key().matches(key);

    tab_key(key, tabs).is_some()
        || crate::infra::config::is_sidebar_key(key)
        || crate::infra::config::quick_key().matches(key)
        || notifications
}

// thread-local: the UI runs on 1 thread; parallel tests keep their own flag
thread_local! {
    static WINDOW_FOCUS: std::cell::Cell<bool> = const { std::cell::Cell::new(true) };
}

/// The terminal's window lost or got the focus (a key: it has it, also without focus reports):
/// the editor hears it at the next draw (Neovim's autoread, an autosave).
pub(crate) fn window_event(event: &Event) {
    match event {
        Event::FocusLost => WINDOW_FOCUS.set(false),
        Event::FocusGained | Event::Key(_) => WINDOW_FOCUS.set(true),
        _ => {}
    }
}

/// Most editors alive at once: a new one ends the longest unused untouched one.
static MAX_SESSIONS: AtomicUsize = AtomicUsize::new(3);

/// Most editors alive at once (`MAX_SESSIONS`).
pub(crate) fn max_sessions() -> usize {
    MAX_SESSIONS.load(Ordering::Relaxed)
}

/// Tests share the process's sessions: 0 eviction, else a test's editor ends in the middle of
/// another test.
#[cfg(test)]
pub(crate) fn keep_all() {
    MAX_SESSIONS.store(usize::MAX, Ordering::Relaxed);
}

/// 1 test with a Helix at a time: they share codehead's config for it and its selection file.
#[cfg(test)]
fn helix_alone() -> std::sync::MutexGuard<'static, ()> {
    static HELIX: Mutex<()> = Mutex::new(());

    HELIX.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// The live sessions, the most recently used last.
static SESSIONS: Mutex<Vec<Session>> = Mutex::new(Vec::new());
/// Checkouts whose editor restarts off the UI thread (the old one must end 1st).
static STARTING: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());

/// Why a restart or a file's open off the UI thread failed: the view's next toast.
static FAILED: Mutex<Option<String>> = Mutex::new(None);

fn failed() -> std::sync::MutexGuard<'static, Option<String>> {
    FAILED.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Why the last restart or open failed (once).
pub(crate) fn take_failure() -> Option<String> {
    failed().take()
}

fn sessions() -> std::sync::MutexGuard<'static, Vec<Session>> {
    SESSIONS.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn starting() -> std::sync::MutexGuard<'static, Vec<PathBuf>> {
    STARTING.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// An editor runs (or starts) on checkout DIR.
pub(crate) fn live(dir: &Path) -> bool {
    sessions().iter().any(|session| session.dir == dir) || starting().iter().any(|starting| starting == dir)
}

/// RUN on DIR's session (now the most recently used, in the palette in use); None: 0 session.
pub(crate) fn with<R>(dir: &Path, run: impl FnOnce(&mut Session) -> R) -> Option<R> {
    let mut all = sessions();
    let at = all.iter().position(|session| session.dir == dir)?;
    let mut session = all.remove(at);

    session.recolor();
    all.push(session);

    all.last_mut().map(run)
}

/// Why an editor did not start.
pub(crate) enum Refused {
    /// The repo's own config waits for the owner's yes.
    Config(Box<Blocked>),
    Failed(String),
}

/// EDITOR on DIR in a COLUMNS x LINES terminal. The 1 way an editor starts: the check of the
/// repo's config is here.
pub(crate) fn start(dir: &Path, editor: Editor, columns: u16, lines: u16) -> Result<(), Refused> {
    let editor = repo_config::check(dir, editor).map_err(Refused::Config)?;
    let (editor, worn) = helix_theme::dress(editor, helix_theme::owner_path());
    let mut session = Session::start(dir, editor, columns, lines).map_err(Refused::Failed)?;

    session.worn = worn;
    claims::listen();
    let mut all = sessions();

    all.push(session);

    if all.len() > max_sessions()
        && let Some(at) = all.iter().position(|session| !session.touched && session.dir != dir)
    {
        all.remove(at).stop(false);
    }

    Ok(())
}

/// DIR's untouched editor ends, EDITOR starts in its place once it did (off the UI thread: 2
/// editors on 1 project fight over its session file).
pub(crate) fn restart(dir: &Path, editor: Editor, columns: u16, lines: u16) {
    let old = {
        let mut all = sessions();

        all.iter()
            .position(|session| session.dir == dir)
            .map(|at| all.remove(at))
    };

    starting().push(dir.to_path_buf());
    let dir = dir.to_path_buf();

    std::thread::spawn(move || {
        if let Some(old) = old {
            old.stop(true);
        }

        let started = start(&dir, editor, columns, lines);

        starting().retain(|starting| *starting != dir);

        if let Err(refused) = started {
            *failed() = Some(match refused {
                Refused::Config(blocked) => blocked.line("alt+1"),
                Refused::Failed(error) => error,
            });
        }

        crate::infra::bus::changed();
    });
}

/// The sessions whose program ended or whose checkout was removed (an archived worktree), gone
/// from the list: (their checkout, their editor's name). A stopped one (ctrl+z) goes on.
pub(crate) fn reap() -> Vec<(PathBuf, String)> {
    let mut all = sessions();
    let (ended, alive): (Vec<Session>, Vec<Session>) = std::mem::take(&mut *all)
        .into_iter()
        .partition(|session| session.exited() || !session.dir.exists());

    *all = alive;
    all.iter().for_each(Session::unstop);

    ended
        .into_iter()
        .map(|session| {
            let gone = (session.dir.clone(), session.editor.name.clone());

            session.stop(false);
            gone
        })
        .collect()
}

/// The toast for a setting that names 0 editor that runs here.
pub(crate) fn no_editor() -> String {
    let setting = crate::infra::config::code_editor();
    if setting == "off" {
        return "code tab editor: off · settings: code_editor".to_string();
    }

    format!("code tab: 0 editor ({setting}) · settings: code_editor: hx, nvim, a command · install: codehead tools")
}

/// How many editors run.
pub(crate) fn count() -> usize {
    sessions().len()
}

/// The 1st ctrl+c's toast: it warns while an editor with the owner's work in it runs.
pub(crate) fn quit_toast() -> &'static str {
    if sessions().iter().any(|session| session.touched) {
        "ctrl+c again: quit · the code tab's editor closes too (save first)"
    } else {
        "ctrl+c again: quit"
    }
}
