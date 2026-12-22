//! 1 thread writes the owner's and codehead's keys to an editor, so they never mix within a key sequence.

use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use alacritty_terminal::Term;
use alacritty_terminal::event_loop::{EventLoopSender, Msg};
use alacritty_terminal::grid::Dimensions;
use alacritty_terminal::index::Column;
use alacritty_terminal::sync::FairMutex;
use alacritty_terminal::term::TermMode;
use alacritty_terminal::term::cell::Flags;
use ratatui::buffer::{Buffer, Cell};
use ratatui::crossterm::event::KeyEvent;
use ratatui::layout::{Position, Rect, Size};

use super::guard::{Guard, Input};
use super::private_keys::MARK;
use crate::infra::pty::Listener;

/// How long Neovim's screen takes after its answer.
pub(super) const DRAWN: Duration = Duration::from_millis(40);

pub(super) enum Job {
    Bytes(Vec<u8>),
    /// The owner's input to a Helix: it stops at a file an agent has (`guard`).
    Owner(Input, Vec<u8>),
    Run(Box<dyn FnOnce(&Keyboard) + Send>),
}

/// What the owner sees in place of codehead's own work in the editor.
#[derive(Default)]
pub(super) struct Veil {
    /// The screen (and its cursor) before codehead asked; None: it does not ask now.
    still: Option<(Buffer, Option<Position>)>,
    /// What the owner saw at the size before the last one: a form closed beside the editor brings that size back.
    before: Option<(Buffer, Option<Position>)>,
    /// The editor's bottom row before an answer to codehead took its place.
    bottom: Vec<Cell>,
    /// The editor read a file again: it shows with the end of codehead's work.
    read: bool,
    /// How often that happened: each time new text dissolves in.
    version: u64,
    /// When the editor last got a new size: its screen of that size is drawn `DRAWN` later.
    resized: Option<Instant>,
}

impl Veil {
    /// TERM's screen into AREA of BUF, an answer to codehead in its bottom row left out.
    fn draw_bare(&self, term: &Term<Listener>, buf: &mut Buffer, area: Rect) -> Option<Position> {
        let cursor = crate::ui::terminal_grid::draw_grid(term, buf, area);

        if bottom_row(term).starts_with(MARK) {
            let row = area.y + area.height.saturating_sub(1);

            (area.x..area.right())
                .zip(&self.bottom)
                .for_each(|(column, cell)| buf[(column, row)].clone_from(cell));
        }

        cursor
    }
}

/// A session's screen and keys, for its own writer thread.
#[derive(Clone)]
pub(super) struct Keyboard {
    pub(super) term: Arc<FairMutex<Term<Listener>>>,
    sender: EventLoopSender,
    veil: Arc<Mutex<Veil>>,
    /// Which of 2 keys asks next: an answer that still shows is never read again.
    pub(super) odd: Arc<AtomicBool>,
    /// The editor's checkout, as the disk names it.
    pub(super) root: PathBuf,
}

impl Keyboard {
    /// The keyboard of TERM and the way into its writer thread (it ends with the last sender).
    pub(super) fn start(
        term: Arc<FairMutex<Term<Listener>>>,
        sender: EventLoopSender,
        root: PathBuf,
    ) -> (Self, Sender<Job>) {
        let keyboard = Self {
            term,
            sender,
            veil: Arc::default(),
            odd: Arc::default(),
            root,
        };
        let (jobs, queue): (Sender<Job>, Receiver<Job>) = channel();
        let writer = keyboard.clone();

        std::thread::spawn(move || writer.work(queue));

        (keyboard, jobs)
    }

    fn work(&self, queue: Receiver<Job>) {
        let mut guard = Guard::default();

        for job in queue {
            self.take(job, &mut guard);
        }
    }

    fn take(&self, job: Job, guard: &mut Guard) {
        match job {
            Job::Bytes(bytes) => self.write(bytes),
            Job::Owner(input, bytes) => self.guarded(guard, input, bytes),
            Job::Run(run) => {
                run(self);
                guard.forget();
            }
        }
    }

    pub(super) fn write(&self, bytes: Vec<u8>) {
        // 0 bytes would block every later one: the event loop waits for them to be taken
        if bytes.is_empty() {
            return;
        }

        let _ = self.sender.send(Msg::Input(bytes.into()));
    }

    pub(super) fn press(&self, key: KeyEvent) {
        let mode = *self.term.lock().mode();

        self.write(crate::infra::pty::key_bytes(key, mode).unwrap_or_default());
    }

    /// The first READY of the screen; None: 0 within LIMIT.
    pub(super) fn wait<T>(&self, limit: Duration, mut ready: impl FnMut(&Term<Listener>) -> Option<T>) -> Option<T> {
        let started = Instant::now();
        let mut found = ready(&self.term.lock());

        while found.is_none() && started.elapsed() < limit {
            std::thread::sleep(Duration::from_millis(2));
            found = ready(&self.term.lock());
        }

        found
    }

    fn veil(&self) -> MutexGuard<'_, Veil> {
        self.veil.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The editor draws at size NEXT from now on; TERM still has the old one.
    pub(super) fn resizes(&self, next: Size) {
        let area = screen_area(&self.term.lock());
        let mut buf = Buffer::empty(area);
        let cursor = self.draw(&mut buf, area);
        let mut veil = self.veil();

        // back at its size: the screen kept there stays, the one of the size in between is of no use
        if veil
            .before
            .as_ref()
            .is_none_or(|(before, _)| before.area.as_size() != next)
        {
            veil.before = Some((buf, cursor));
        }

        veil.resized = Some(Instant::now());
    }

    /// RUN with the screen as it was: 0 list of codehead's flashes up.
    pub(super) fn veiled<T>(&self, run: impl FnOnce() -> T) -> T {
        // a screen kept before the editor redrew at its new size shows cut off (a form opened beside it)
        let since = self.veil().resized.map(|resized| resized.elapsed());

        if let Some(since) = since {
            std::thread::sleep(DRAWN.saturating_sub(since));
        }

        self.keep_bottom();

        let mut veil = self.veil();

        let still = {
            let term = self.term.lock();
            let area = screen_area(&term);
            let mut buf = Buffer::empty(area);
            let cursor = veil.draw_bare(&term, &mut buf, area);

            (buf, cursor)
        };

        veil.still = Some(still);
        drop(veil);

        let done = run();

        let mut veil = self.veil();

        veil.still = None;
        veil.version += u64::from(std::mem::take(&mut veil.read));
        drop(veil);

        crate::infra::bus::changed();

        done
    }

    /// The text codehead's work under the veil left is new to the owner.
    pub(super) fn mark_read(&self) {
        self.veil().read = true;
    }

    /// RUN has the editor read files again over its socket: what it draws for it shows at once.
    pub(super) fn read_under_veil<T>(&self, run: impl FnOnce() -> T) -> T {
        self.veiled(|| {
            let done = run();

            // the answer and the screen come on 2 ways
            std::thread::sleep(DRAWN);
            self.mark_read();
            done
        })
    }

    pub(super) fn version(&self) -> u64 {
        self.veil().version
    }

    /// Keeps the bottom row before an answer to codehead overwrites it; under the veil it is kept already.
    pub(super) fn keep_bottom(&self) {
        if self.veil().still.is_some() {
            return;
        }

        let term = self.term.lock();
        let columns = term.columns() as u16;

        if bottom_row(&term).starts_with(MARK) {
            return;
        }

        let row = crate::ui::terminal_grid::row_cells(&term, term.screen_lines() - 1, columns);

        drop(term);
        self.veil().bottom = row;
    }

    /// Draws the editor's screen without codehead's own work in it; returns the cursor's position when it shows.
    pub(super) fn draw(&self, buf: &mut Buffer, area: Rect) -> Option<Position> {
        let veil = self.veil();

        if let Some(still) = &veil.still {
            // of another size (a form opened or closed beside the editor): the last screen of this one, else what fits
            let sized = |screen: &&(Buffer, Option<Position>)| screen.0.area.as_size() == area.as_size();
            let before = veil.before.as_ref().filter(sized).filter(|_| !sized(&still));
            let (still, cursor) = before.unwrap_or(still);
            let shown = |at: Position| Position::new(area.x + at.x, area.y + at.y);
            let fits = still.area.intersection(Rect::new(0, 0, area.width, area.height));

            fits.positions().for_each(|at| buf[shown(at)].clone_from(&still[at]));

            return cursor.filter(|at| fits.contains(*at)).map(shown);
        }

        veil.draw_bare(&self.term.lock(), buf, area)
    }
}

fn screen_area<T>(term: &Term<T>) -> Rect {
    Rect::new(0, 0, term.columns() as u16, term.screen_lines() as u16)
}

/// ROW of TERM's screen as text, 1 char per cell (`\0`: the 2nd half of a wide one).
pub(super) fn row_text<T>(term: &Term<T>, row: usize) -> String {
    let line = &term.grid()[alacritty_terminal::index::Line(row as i32)];

    (0..term.columns())
        .map(|column| &line[Column(column)])
        .map(|cell| {
            if cell.flags.contains(Flags::WIDE_CHAR_SPACER) {
                '\0'
            } else {
                cell.c
            }
        })
        .collect()
}

/// Helix's bottom row: its prompt, its messages. 0 buffer text ever is in it.
pub(super) fn bottom_row<T>(term: &Term<T>) -> String {
    row_text(term, term.screen_lines().saturating_sub(1))
}

/// Its full screen is up.
pub(super) fn started(term: &Term<Listener>) -> Option<()> {
    term.mode().contains(TermMode::ALT_SCREEN).then_some(())
}
