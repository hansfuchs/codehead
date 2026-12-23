use super::subscription;
use super::{Backend, Duration, Exit, Instant, Msg, Path, Peek, Receiver, Terminal, View, store, subscribe};

pub(crate) fn run<B: Backend>(
    term: &mut Terminal<B>,
    id: &str,
    cwd: &Path,
    title: &str,
    note: Option<&str>,
) -> Result<Exit, String> {
    run_with(
        term,
        id,
        cwd,
        title,
        note,
        &mut crate::infra::terminal::read_ready,
        None,
    )
    .map(|exit| exit.unwrap_or(Exit::Back))
}

/// Perf suite: the view of thread ID up to its 1st frame on TERM, as `run_with` opens it.
#[cfg(test)]
pub(crate) fn open_1st_frame<B: Backend>(term: &mut Terminal<B>, id: &str, cwd: &Path) -> Result<(), String> {
    let (tx, _rx) = crate::infra::bus::channel();
    let _sub = subscribe(id, tx.clone());
    let mut view = View::new(id, cwd, "", tx);

    view.save_prompt();
    crate::ui::thread_card::mark_seen_now(id);

    term.draw(|frame| view.draw(frame))
        .map(|_| ())
        .map_err(|error| error.to_string())
}

/// Perf suite: a view on CWD with EDITOR in its code tab. Each call: 1 typed key, then 1 frame of WIDTH x HEIGHT.
#[cfg(test)]
pub(crate) fn code_key_frame(
    cwd: &Path,
    editor: crate::features::code::Editor,
    (width, height): (u16, u16),
) -> impl FnMut(char) {
    let (tx, rx) = crate::infra::bus::channel();
    let mut view = View::new("perf-code-tab", cwd, "", tx);
    let mut term = Terminal::new(ratatui::backend::TestBackend::new(width, height)).expect("a test terminal");

    view.start_editor(editor);

    move |typed| {
        // the view's channel stays open: its sends must not fail
        let _open = &rx;

        view.key(super::KeyEvent::new(
            super::KeyCode::Char(typed),
            super::KeyModifiers::NONE,
        ));
        term.draw(|frame| view.draw(frame)).expect("a test frame");
    }
}

/// EXIT of a sub-thread's view: back (esc esc) goes to MAIN, the thread it runs for, not to the start screen.
pub(super) fn to_main(exit: Exit, main: Option<&str>) -> Exit {
    match (exit, main.and_then(store::load)) {
        (Exit::Back, Some(thread)) => Exit::Open {
            id: thread.id.clone(),
            dir: thread.work_dir(),
            title: thread.title.clone(),
            note: String::new(),
        },
        (exit, _) => exit,
    }
}

/// The view of 1 thread, a step at a time: `run_with` loops it, the lab steps it between its own frames.
pub(crate) struct Runtime {
    pub(super) id: String,
    pub(super) main: Option<String>,
    pub(super) kickoff: Option<Instant>,
    pub(super) view: View,
    pub(super) messages: Receiver<Msg>,
    pub(super) topics: crate::infra::bus::Topics,
    pub(super) opening: Option<Instant>,
    pub(super) drawn: Instant,
    pub(super) dirty: bool,
    pub(super) wake: bool,
    pub(super) sequences_due: bool,
    pub(super) notes_version: u64,
    _subscription: subscription::Unsub,
}

/// A hook of `run_with`, run each loop: it adds events, handled as the terminal's. True: the view ends.
pub(crate) type Hook<'hook> = dyn FnMut(&Peek, &mut Vec<ratatui::crossterm::event::Event>) -> bool + 'hook;

/// Where a step gets its events: it waits that long at most.
pub(crate) type Reader<'reader> =
    dyn FnMut(Duration) -> Result<Vec<(ratatui::crossterm::event::Event, Instant)>, String> + 'reader;

pub(crate) enum Step {
    Next,
    Exit(Option<Exit>),
}

pub(crate) fn run_with<B: Backend>(
    term: &mut Terminal<B>,
    id: &str,
    cwd: &Path,
    title: &str,
    note: Option<&str>,
    read: &mut Reader,
    mut hook: Option<&mut Hook>,
) -> Result<Option<Exit>, String> {
    let mut runtime = Runtime::new(id, cwd, title, note)?;

    loop {
        match runtime.step(term, &mut hook, read)? {
            Step::Next => {}
            Step::Exit(exit) => return Ok(exit),
        }
    }
}

impl Runtime {
    pub(crate) fn new(id: &str, cwd: &Path, title: &str, note: Option<&str>) -> Result<Self, String> {
        let thread = store::load(id).ok_or_else(|| format!("no thread {id}"))?;
        let kickoff = thread.kickoff.then(Instant::now);
        let (tx, messages) = crate::infra::bus::channel();
        let subscription = subscribe(id, tx.clone());

        crate::engine::trace("view new …");
        let opened = Instant::now();
        let mut view = View::new(id, cwd, title, tx);

        crate::engine::trace("view new");

        prepare_view(&mut view, id, note);

        Ok(Self {
            id: id.to_string(),
            main: thread.of,
            kickoff,
            view,
            messages,
            topics: crate::infra::bus::subscribe(),
            opening: Some(opened),
            drawn: Instant::now().checked_sub(Duration::from_secs(1)).unwrap(),
            dirty: true,
            wake: true,
            sequences_due: true,
            notes_version: crate::domain::notifications::version() + crate::infra::bus::version(),
            _subscription: subscription,
        })
    }

    pub(crate) fn step<B: Backend>(
        &mut self,
        term: &mut Terminal<B>,
        hook: &mut Option<&mut Hook>,
        read: &mut Reader,
    ) -> Result<Step, String> {
        self.notifications_changed();
        let every = self.frame_interval();

        self.draw_frame(term, every)?;

        if self.hook_done(hook) {
            return Ok(Step::Exit(None));
        }

        if self.read_keys(every, read)? {
            return Ok(Step::Exit(Some(self.exit())));
        }

        self.outside(term);

        if let Some(exit) = self.subthread_exit() {
            return Ok(Step::Exit(Some(exit)));
        }

        if self.view.handoff_due() || self.view.fork_due() {
            return Ok(Step::Exit(Some(self.exit())));
        }

        let pane = self.view.panes.pane;
        let _watch = crate::engine::watch(move || format!("view: tick {pane:?}"));

        self.poll();

        // a draft held back while typing goes to disk (`save_prompt_soon`)
        self.view.save_prompt_soon();

        while let Ok(message) = self.messages.try_recv() {
            self.message(message);
        }

        self.refresh();

        Ok(Step::Next)
    }

    fn hook_done(&mut self, hook: &mut Option<&mut Hook>) -> bool {
        let Some(hook) = hook.as_mut() else {
            return false;
        };

        let mut scripted = Vec::new();

        let done = hook(
            &Peek {
                pane: self.view.panes.pane,
                menu: self.view.menu.is_some(),
                ide: std::mem::take(&mut self.view.ide.tutor_ide),
            },
            &mut scripted,
        );

        // a scripted key never ends the view: the hook does
        for event in scripted {
            self.event(event, Instant::now());
        }

        done
    }

    fn exit(&mut self) -> Exit {
        // a draft held back while typing (`save_prompt_soon`): on disk before the view goes
        self.view.save_prompt();
        crate::ui::thread_card::mark_seen_now(&self.id);

        // the editor stays up for the next visit, and hears it lost the keys (autosave on blur)
        self.view.leave_code();
        self.view.send_cursor_shape();
        to_main(std::mem::replace(&mut self.view.exit, Exit::Back), self.main.as_deref())
    }

    fn subthread_exit(&self) -> Option<Exit> {
        let main = self.main.as_deref()?;

        if store::thread_dir(&self.id).join("thread.json").is_file() {
            return None;
        }

        let thread = store::load(main)?;

        Some(Exit::Open {
            id: thread.id.clone(),
            dir: thread.work_dir(),
            title: thread.title.clone(),
            note: "the sub-thread ended: its result is in the stream".into(),
        })
    }
}

fn prepare_view(view: &mut View, id: &str, note: Option<&str>) {
    if crate::domain::handoff::writing(id) == crate::domain::handoff::Writing::Busy {
        view.start_handoff_wait();
    } else if let Some(draft) = crate::domain::handoff::take_draft(id) {
        view.prompt.input.set_text(&draft);
        view.prompt.input.move_end();
    }

    if let Some(note) = note.filter(|note| !note.is_empty()) {
        view.toast(note.to_string());
    }

    view.save_prompt();
    crate::ui::thread_card::mark_seen_now(id);
}
