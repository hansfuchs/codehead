//! The code tab's shells, a list per checkout: they live for the process, both screens show the same ones.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use crate::infra::pty::{INTERRUPTED, Program, Pty};

/// Most terminals of 1 checkout: 1 digit picks each.
pub(crate) const MOST: usize = 9;
pub(crate) const FULL: &str = "Nine terminals is the most per checkout. End one first.";

const SCROLLBACK: usize = 10_000;

/// A shell that ends with an error this fast never ran: its words stay.
const FAILED_START: Duration = Duration::from_secs(1);

/// How often the shells are asked what runs in them.
const TICK: Duration = Duration::from_secs(1);

/// How a terminal is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum State {
    /// The shell waits.
    Idle,
    Runs,
    /// The last command's exit code.
    Failed(i32),
    NoStart,
}

pub(crate) struct Terminal {
    /// 1 to 9, its own until it ends.
    pub number: usize,
    /// Terminals of 1 group are tiled together; the list holds them side by side.
    pub group: u64,
    /// None: it did not start (`failure` says why).
    pub pty: Option<Pty>,
    pub failure: Option<String>,
    shell: String,
    command: Option<String>,
    started: Instant,
    /// The failures the owner saw.
    seen: u64,
    /// Its output, opened in the editor: gone with it.
    output: Option<PathBuf>,
}

impl Terminal {
    fn start(number: usize, group: u64, dir: &Path, size: (u16, u16)) -> Self {
        let argv = shell();
        let shims = crate::engine::build::current().map_or_default(|build| build.dir);
        let path = crate::infra::pushlock::path_with_shims(&shims)
            .to_string_lossy()
            .into_owned();
        let program = Program {
            dir: dir.to_path_buf(),
            argv: argv.clone(),
            env: vec![("PATH".into(), path)],
            scrollback: SCROLLBACK,
        };
        let started = Pty::start(&program, size.0, size.1);

        Self {
            number,
            group,
            failure: started.as_ref().err().cloned(),
            pty: started.ok(),
            shell: argv[0].rsplit('/').next().unwrap_or_default().to_string(),
            command: None,
            started: Instant::now(),
            seen: 0,
            output: None,
        }
    }

    /// What runs in it, else its shell.
    pub(crate) fn name(&self) -> &str {
        self.command.as_deref().unwrap_or(&self.shell)
    }

    /// The command that runs, asked now.
    pub(crate) fn running(&self) -> Option<String> {
        self.pty.as_ref()?.command()
    }

    pub(crate) fn state(&self) -> State {
        if self.failure.is_some() {
            return State::NoStart;
        }

        if self.command.is_some() {
            return State::Runs;
        }

        match self.pty.as_ref().and_then(|pty| pty.exits.last()) {
            Some(code) if code != 0 && code != INTERRUPTED => State::Failed(code),
            _ => State::Idle,
        }
    }

    fn failures(&self) -> u64 {
        self.pty.as_ref().map_or(0, |pty| pty.exits.failures()) + u64::from(self.failure.is_some())
    }

    /// Something failed in it since the owner last saw it.
    pub(crate) fn missed(&self) -> bool {
        self.failures() > self.seen
    }

    /// The owner sees it now.
    pub(crate) fn look(&mut self) {
        self.seen = self.failures();
    }

    /// Its shell ended: with an error at once, its last words stay as the reason. True: it goes.
    fn ended(&mut self) -> bool {
        if self.failure.is_some() || !self.pty.as_ref().is_some_and(Pty::exited) {
            return false;
        }

        let code = self.pty.as_ref().and_then(Pty::exit_code).unwrap_or(0);
        if code == 0 || self.started.elapsed() > FAILED_START {
            return true;
        }

        let words = self.pty.as_ref().map(|pty| screen_text(&pty.term.lock()));
        let words = words.as_deref().unwrap_or_default().trim();

        self.failure = Some(if words.is_empty() {
            format!("{} ended with {code}", self.shell)
        } else {
            words.to_string()
        });

        false
    }

    /// Ends it, 2 s at most.
    fn end(self) {
        if let Some(output) = &self.output {
            let _ = std::fs::remove_file(output);
        }

        if let Some(pty) = self.pty {
            pty.end();
        }
    }

    /// The lines on its screen (scrolled back: those), blank ones at the end cut.
    pub(crate) fn visible(&self) -> String {
        self.pty
            .as_ref()
            .map_or_else(String::new, |pty| screen_text(&pty.term.lock()))
    }

    pub(crate) fn selected(&self) -> Option<String> {
        let text = self.pty.as_ref()?.term.lock().selection_to_string()?;

        (!text.trim().is_empty()).then_some(text)
    }
}

/// The shell in use: `$SHELL`, else the account's, else sh. A login shell on macOS, as its terminals start.
fn shell() -> Vec<String> {
    // tests: 0 config of the owner's shell
    if cfg!(test) {
        return vec!["/bin/sh".into()];
    }

    let shell = std::env::var("SHELL")
        .ok()
        .filter(|shell| !shell.is_empty())
        .or_else(crate::infra::pty::account_shell)
        .unwrap_or_else(|| "/bin/sh".into());

    let login = cfg!(target_os = "macos").then(|| "-l".to_string());

    std::iter::once(shell).chain(login).collect()
}

fn screen_text<T>(term: &alacritty_terminal::Term<T>) -> String {
    use alacritty_terminal::grid::Dimensions;
    use alacritty_terminal::index::{Column, Line, Point};

    let offset = term.grid().display_offset() as i32;
    let start = Point::new(Line(-offset), Column(0));
    let end = Point::new(Line(term.screen_lines() as i32 - 1 - offset), term.last_column());

    term.bounds_to_string(start, end).trim_end().to_string()
}

/// The terminals of 1 checkout.
#[derive(Default)]
pub(crate) struct Terminals {
    dir: PathBuf,
    /// Group after group, in the order they are drawn.
    pub all: Vec<Terminal>,
    /// The number of the one the owner is in, and of the one before.
    pub current: usize,
    previous: usize,
    /// The pane shows.
    pub open: bool,
    groups: u64,
}

impl Terminals {
    pub(crate) fn at(&self, number: usize) -> Option<&Terminal> {
        self.all.iter().find(|terminal| terminal.number == number)
    }

    pub(crate) fn now(&self) -> Option<&Terminal> {
        self.at(self.current)
    }

    pub(crate) fn now_mut(&mut self) -> Option<&mut Terminal> {
        self.all.iter_mut().find(|terminal| terminal.number == self.current)
    }

    /// The numbers tiled with NUMBER, it included.
    pub(crate) fn group(&self, number: usize) -> Vec<usize> {
        let group = self.at(number).map(|terminal| terminal.group);

        self.all
            .iter()
            .filter(|terminal| Some(terminal.group) == group)
            .map(|terminal| terminal.number)
            .collect()
    }

    /// The 1st terminal with a failure the owner has not seen, and how many there are.
    pub(crate) fn missed(&self) -> Option<(usize, usize)> {
        let mut missed = self.all.iter().filter(|terminal| terminal.missed());
        let first = missed.next()?.number;

        Some((first, 1 + missed.count()))
    }

    pub(crate) fn running(&self) -> usize {
        self.all
            .iter()
            .filter(|terminal| terminal.state() == State::Runs)
            .count()
    }

    /// Terminal NUMBER is the one the owner is in.
    pub(crate) fn go(&mut self, number: usize) {
        if number == self.current || self.at(number).is_none() {
            return;
        }

        self.previous = self.current;
        self.current = number;
    }

    /// A new terminal of SIZE; TILED: next to the current one, in its group.
    pub(crate) fn add(&mut self, tiled: bool, size: (u16, u16)) -> Result<(), &'static str> {
        let number = (1..=MOST).find(|number| self.at(*number).is_none()).ok_or(FULL)?;
        let beside = self
            .all
            .iter()
            .position(|terminal| tiled && terminal.number == self.current);

        let (at, group) = match beside {
            Some(at) => (at + 1, self.all[at].group),
            None => (self.all.len(), self.groups + 1),
        };

        self.groups = self.groups.max(group);
        self.all.insert(at, Terminal::start(number, group, &self.dir, size));
        self.previous = self.current;
        self.current = number;
        watch();

        Ok(())
    }

    /// The current terminal once more, after a start that failed.
    pub(crate) fn again(&mut self, size: (u16, u16)) {
        let dir = self.dir.clone();

        let Some(terminal) = self.now_mut().filter(|terminal| terminal.failure.is_some()) else {
            return;
        };

        let fresh = Terminal::start(terminal.number, terminal.group, &dir, size);
        let old = std::mem::replace(terminal, fresh);

        std::thread::spawn(move || old.end());
    }

    /// Terminal NUMBER ends off this thread; its neighbour in the group is the current one, else the one before.
    pub(crate) fn end(&mut self, number: usize) {
        if let Some(gone) = self.take(number) {
            std::thread::spawn(move || gone.end());
        }
    }

    fn take(&mut self, number: usize) -> Option<Terminal> {
        let at = self.all.iter().position(|terminal| terminal.number == number)?;
        let gone = self.all.remove(at);

        if number == self.current {
            let near = [Some(at), at.checked_sub(1)]
                .into_iter()
                .flatten()
                .filter_map(|near| self.all.get(near))
                .find(|terminal| terminal.group == gone.group)
                .map(|terminal| terminal.number);

            self.current = near
                .or_else(|| self.at(self.previous).map(|terminal| terminal.number))
                .or_else(|| self.all.first().map(|terminal| terminal.number))
                .unwrap_or(0);
        }

        self.open &= !self.all.is_empty();

        Some(gone)
    }

    /// Removes the terminals whose shell ended.
    fn reap(&mut self) -> bool {
        let ended: Vec<usize> = self
            .all
            .iter_mut()
            .filter_map(|terminal| terminal.ended().then_some(terminal.number))
            .collect();

        for number in &ended {
            self.end(*number);
        }

        !ended.is_empty()
    }

    /// NUMBER's whole output in a file only the owner reads; its first line says if the oldest lines are gone.
    pub(crate) fn output(&mut self, number: usize) -> Result<PathBuf, String> {
        use alacritty_terminal::grid::Dimensions;

        let name = format!("{}-{:x}-{number}.txt", std::process::id(), name_hash(&self.dir));
        let terminal = self
            .all
            .iter_mut()
            .find(|terminal| terminal.number == number)
            .ok_or("no such terminal")?;
        let pty = terminal.pty.as_ref().ok_or("it did not start")?;

        let (text, full) = {
            let term = pty.term.lock();
            let start =
                alacritty_terminal::index::Point::new(term.topmost_line(), alacritty_terminal::index::Column(0));
            let end = alacritty_terminal::index::Point::new(term.bottommost_line(), term.last_column());

            (term.bounds_to_string(start, end), term.history_size() >= SCROLLBACK)
        };

        let first = if full {
            format!("(the oldest lines are gone: a terminal keeps {SCROLLBACK})\n")
        } else {
            String::new()
        };

        let dir = crate::engine::terminal_output_dir();
        let path = dir.join(name);

        write_private(&dir, &path, &format!("{first}{}\n", text.trim_end())).map_err(|error| error.to_string())?;
        terminal.output = Some(path.clone());

        Ok(path)
    }
}

/// 1 name per checkout, without its path.
fn name_hash(dir: &Path) -> u64 {
    use std::hash::{DefaultHasher, Hash, Hasher};

    let mut hasher = DefaultHasher::new();

    dir.hash(&mut hasher);
    hasher.finish()
}

fn write_private(dir: &Path, path: &Path, text: &str) -> std::io::Result<()> {
    use std::io::Write;
    use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};

    std::fs::DirBuilder::new().recursive(true).mode(0o700).create(dir)?;
    sweep(dir);

    // a file made before with other rights would keep them
    let _ = std::fs::remove_file(path);

    std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(path)?
        .write_all(text.as_bytes())
}

/// Removes the output files in DIR of a codehead that crashed: their names start with its pid.
fn sweep(dir: &Path) {
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let name = entry.file_name();
        let owner = name
            .to_str()
            .and_then(|name| name.split('-').next()?.parse::<u32>().ok());

        if owner.is_some_and(|pid| !crate::infra::process_environ::alive(pid)) {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

static ALL: Mutex<Vec<Terminals>> = Mutex::new(Vec::new());

fn all() -> MutexGuard<'static, Vec<Terminals>> {
    ALL.lock().unwrap_or_else(PoisonError::into_inner)
}

/// RUN on the terminals of checkout DIR.
pub(crate) fn with<R>(dir: &Path, run: impl FnOnce(&mut Terminals) -> R) -> R {
    let mut all = all();

    let at = all
        .iter()
        .position(|terminals| terminals.dir == dir)
        .unwrap_or_else(|| {
            all.push(Terminals {
                dir: dir.to_path_buf(),
                ..Terminals::default()
            });

            all.len() - 1
        });

    run(&mut all[at])
}

/// Terminals whose shell ended go, and those of a checkout that is gone. True: a change.
pub(crate) fn reap() -> bool {
    let mut all = all();
    let mut changed = false;

    for terminals in all.iter_mut() {
        changed |= terminals.reap();
    }

    let (gone, alive): (Vec<_>, Vec<_>) = std::mem::take(&mut *all)
        .into_iter()
        .partition(|terminals| !terminals.all.is_empty() && !terminals.dir.exists());

    *all = alive;
    drop(all);

    changed |= !gone.is_empty();
    end_all(gone);

    changed
}

/// Each terminal of GONE ends on its own thread. The threads, to wait for.
fn end_all(gone: Vec<Terminals>) -> Vec<std::thread::JoinHandle<()>> {
    gone.into_iter()
        .flat_map(|terminals| terminals.all)
        .map(|terminal| std::thread::spawn(move || terminal.end()))
        .collect()
}

/// Ends the terminals in checkout DIR and waits for it, 2 s at most.
pub(crate) fn end_in(dir: &Path) {
    let real = |path: &Path| path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
    let dir = real(dir);

    let gone = {
        let mut all = all();
        let (gone, alive): (Vec<_>, Vec<_>) = std::mem::take(&mut *all)
            .into_iter()
            .partition(|terminals| real(&terminals.dir) == dir);

        *all = alive;
        gone
    };

    for ending in end_all(gone) {
        let _ = ending.join();
    }
}

/// codehead quits: the shells hang up with it, their output files go now.
pub(crate) fn forget_output() {
    for output in all()
        .iter()
        .flat_map(|terminals| &terminals.all)
        .filter_map(|terminal| terminal.output.as_ref())
    {
        let _ = std::fs::remove_file(output);
    }
}

/// The commands that run in terminals, as the owner typed them.
pub(crate) fn commands() -> Vec<String> {
    all()
        .iter()
        .flat_map(|terminals| &terminals.all)
        .filter_map(Terminal::running)
        .collect()
}

/// 1 thread, from the 1st terminal on, asks every shell once a second what runs in it.
fn watch() {
    static WATCHES: AtomicBool = AtomicBool::new(false);

    if WATCHES.swap(true, Ordering::Relaxed) {
        return;
    }

    std::thread::spawn(|| {
        loop {
            tick();
        }
    });
}

fn tick() {
    std::thread::sleep(TICK);

    if refresh(&mut all()) {
        crate::infra::bus::changed();
    }
}

/// What runs in each terminal, asked again. True: a change, or a checkout is gone.
fn refresh(all: &mut [Terminals]) -> bool {
    let mut changed = false;

    for terminals in all {
        changed |= !terminals.all.is_empty() && !terminals.dir.exists();

        for terminal in &mut terminals.all {
            let command = terminal.running();

            changed |= command != terminal.command;
            terminal.command = command;
        }
    }

    changed
}

#[cfg(test)]
#[path = "terminals_tests.rs"]
mod tests;
