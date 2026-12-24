use std::time::Instant;

use super::form::take_skip;
use super::repair::{Threads, draft_task, gone};
use super::{
    BACK, Coach, DONE, Duration, Form, HashMap, Member, Path, Place, QUIT, REPO_EVERY, Rect, Spec, Task, Terminal,
    TerminalOptions, Viewport, chrome, headless, io, json, layout, new_thread, run_dir, sandbox, sandbox_root, size,
    size_gate, store, sweep, wipe,
};

/// How long the 1st esc esc waits for the 2nd.
const LEAVE_AGAIN: Duration = Duration::from_secs(6);

type TutorialTerminal = Terminal<ratatui::prelude::CrosstermBackend<crate::ui::frames::Frames>>;
type ThreadExit = crate::screens::thread_view::Exit;

struct TutorialContext<'context> {
    repo: &'context Path,
    spec: &'context Spec,
    root: &'context Path,
}
struct TerminalState {
    out: io::Stdout,
    tty: crate::ui::terminal::Tty,
    top: TutorialTerminal,
}
struct StageState {
    coach: Coach,
    tails: HashMap<String, store::Tail>,
    stage: Option<String>,
    prev: String,
    threads: Threads,
    /// Shown when the next view opens.
    note: Option<String>,
    /// The 1st esc esc before the end of the quests: a 2nd one leaves.
    leaving: Option<Instant>,
}
struct TutorialSession<'context> {
    context: TutorialContext<'context>,
    terminal: TerminalState,
    progress: StageState,
}
#[derive(Clone, Copy)]
struct StageLayout {
    width: u16,
    height: u16,
    view: Rect,
    side: Option<Rect>,
}
enum StageChoice {
    Thread(String),
    Repeat,
    End(i32),
}

/// The screen: chrome + quests, then the stages (a thread's view, the new-thread form). The exit code.
pub(super) fn show(main: &str, seeded: &str, repo: &Path, spec: &Spec, root: &Path) -> i32 {
    let mut out = io::stdout();
    let mut tty = crate::ui::terminal::Tty { enhanced: false };
    if tty.enter(&mut out).is_err() {
        return BACK;
    }

    let Ok(mut top) = Terminal::new(crate::ui::frames::backend()) else {
        tty.leave(&mut out);
        return BACK;
    };

    wipe(&mut top);

    if let Some(code) = size_gate(&mut top) {
        tty.release(&mut out);
        return code;
    }

    let coach = Coach::new(&spec.crew);

    draft_task(main, root);

    run_session(TutorialSession {
        context: TutorialContext { repo, spec, root },
        terminal: TerminalState { out, tty, top },
        progress: StageState {
            coach,
            tails: HashMap::new(),
            stage: Some(main.to_string()),
            prev: main.to_string(),
            threads: Threads {
                main: main.to_string(),
                seeded: seeded.to_string(),
                started: None,
            },
            note: None,
            leaving: None,
        },
    })
}

fn run_session(mut session: TutorialSession<'_>) -> i32 {
    let code = loop {
        // each stage (and each resize): the layout of the size now, the chrome drawn whole
        let (width, height) = size();
        let (view, side) = layout(width, height);
        let stage = StageLayout {
            width,
            height,
            view,
            side,
        };

        wipe(&mut session.terminal.top);
        let _ = session
            .terminal
            .top
            .draw(|canvas| chrome(canvas, &session.progress.coach, session.context.spec.dry, view, side));

        let id = match prepare_stage(&mut session) {
            StageChoice::Thread(id) => id,
            StageChoice::Repeat => continue,
            StageChoice::End(code) => break code,
        };

        let result = run_thread(&mut session, &id, stage);
        if let Some(code) = apply_exit(&mut session, id, result) {
            break code;
        }
    };

    session.terminal.tty.release(&mut session.terminal.out);
    code
}

fn prepare_stage(session: &mut TutorialSession<'_>) -> StageChoice {
    if repair_threads(session).is_err() {
        return StageChoice::End(BACK);
    }

    if let Some(id) = session.progress.stage.clone() {
        return StageChoice::Thread(id);
    }

    // the new-thread form
    match new_thread(
        &mut session.terminal.top,
        &mut session.progress.coach,
        session.context.spec,
        session.context.repo,
        session.context.root,
    ) {
        Some(Form::Started(new, note)) => {
            session.progress.threads.started = Some(new.clone());
            session.progress.stage = Some(new);
            session.progress.note = note;
        }
        Some(Form::Quit) => return StageChoice::End(QUIT),
        _ => session.progress.stage = Some(session.progress.prev.clone()),
    }

    StageChoice::Repeat
}

/// Every thread a quest needs is there; a stage whose thread is gone goes to the tutorial's thread.
fn repair_threads(session: &mut TutorialSession<'_>) -> Result<(), String> {
    let context = &session.context;
    let StageState {
        coach,
        threads,
        note,
        stage,
        prev,
        ..
    } = &mut session.progress;

    if threads.broken(coach) {
        *note = Some(
            threads
                .repair(coach, &context.spec.crew, context.repo, context.root)?
                .into(),
        );
    }

    for id in stage.iter_mut().chain([prev]) {
        if gone(id) {
            id.clone_from(&threads.main);
        }
    }

    Ok(())
}

fn apply_exit(
    session: &mut TutorialSession<'_>,
    id: String,
    result: Result<Option<ThreadExit>, String>,
) -> Option<i32> {
    let progress = &mut session.progress;

    match result {
        Ok(Some(ThreadExit::Open { id: new, .. })) => {
            progress.prev = id;
            progress.stage = Some(new);
        }
        Ok(Some(ThreadExit::Home(crate::screens::quick_menu::Home::New))) => {
            // earlier: the form opens all the same, its panel names the way back
            if matches!(progress.coach.current(), Some(Task::Menu2 | Task::New)) {
                progress.coach.reach(Task::New);
            }

            progress.prev = id;
            progress.stage = None;
        }
        // other start-screen tabs: not in the tutorial, the thread again
        Ok(None | Some(ThreadExit::Home(_))) => {}
        Ok(Some(ThreadExit::Back)) => return leave(progress, &id),
        Ok(Some(ThreadExit::Quit)) => return Some(QUIT),
        // deleted: made again before the next view
        Err(_) if gone(&id) => {}
        Err(_) => return Some(BACK),
    }

    None
}

/// esc esc in thread ID: the end at a stop, else only the 2nd time. A deleted thread's view ends the same way: not meant.
fn leave(progress: &mut StageState, id: &str) -> Option<i32> {
    // a delete runs in the background: the view is gone before the thread
    std::thread::sleep(Duration::from_millis(300));

    if gone(id) {
        return None;
    }

    let coach = &progress.coach;
    if coach.at_stop() || matches!(coach.current(), None | Some(Task::Leave)) {
        return Some(DONE);
    }

    if id != progress.threads.main && !coach.is_done(Task::Merged) {
        progress.stage = Some(progress.threads.main.clone());
        return None;
    }

    if progress.leaving.is_some_and(|at| at.elapsed() < LEAVE_AGAIN) {
        return Some(if coach.finished() { DONE } else { BACK });
    }

    progress.leaving = Some(Instant::now());
    progress.note = Some("esc esc again: leave the tutorial".into());

    None
}

fn run_thread(session: &mut TutorialSession<'_>, id: &str, stage: StageLayout) -> Result<Option<ThreadExit>, String> {
    let Ok(mut term) = Terminal::with_options(
        crate::ui::frames::backend(),
        TerminalOptions {
            viewport: Viewport::Fixed(stage.view),
        },
    ) else {
        return Err(String::new());
    };

    let dir = store::load(id).map_or_else(|| session.context.repo.to_path_buf(), |thread| thread.work_dir());
    let title = store::load(id).map_or_default(|thread| thread.title);
    let top = &mut session.terminal.top;
    let context = &session.context;
    let progress = &mut session.progress;
    let note = progress.note.take();
    let skip = std::cell::Cell::new(false);
    let mut checked = Instant::now();
    let mut dirty = true;

    progress.enter(id);

    let mut hook = |peek: &crate::screens::thread_view::Peek, _: &mut Vec<_>| {
        dirty |= progress.see(id, peek, context.repo);
        dirty |= skip.take() && progress.coach.skip();

        if std::mem::take(&mut dirty) {
            let _ = top.draw(|canvas| chrome(canvas, &progress.coach, context.spec.dry, stage.view, stage.side));
        }

        let due = checked.elapsed() > REPO_EVERY;

        if due {
            checked = Instant::now();
        }

        // a resize, a thread gone: the view ends, the loop lays the screen out again or repairs
        size() != (stage.width, stage.height) || (due && progress.threads.broken(&progress.coach))
    };

    let mut read = |wait| {
        let mut batch = crate::infra::terminal::read_ready(wait)?;

        skip.set(take_skip(&mut batch) || skip.get());

        Ok(batch)
    };

    crate::screens::thread_view::run_with(&mut term, id, &dir, &title, note.as_deref(), &mut read, Some(&mut hook))
}

impl StageState {
    /// The view of thread ID opens.
    fn enter(&mut self, id: &str) {
        self.tails.entry(id.to_string()).or_insert_with(|| store::Tail::new(id));

        self.coach.place = if id == self.threads.main {
            Place::Main
        } else {
            Place::Other
        };
    }

    /// What happened since the last look, in the view of thread ID. Up to the merge only the tutorial's thread counts.
    fn see(&mut self, id: &str, peek: &crate::screens::thread_view::Peek, repo: &Path) -> bool {
        let coach = &mut self.coach;
        let main = &self.threads.main;
        let mut moved = std::mem::replace(&mut coach.pane, peek.pane) != peek.pane;

        for (thread, tail) in &mut self.tails {
            let events = tail.read();

            moved |= (thread == main || coach.is_done(Task::Merged)) && coach.see(&events);
        }

        moved |= (id == main || coach.is_done(Task::Merged)) && coach.see_view(peek);
        moved |= coach.see_repo(repo);

        if id == self.threads.seeded && matches!(coach.current(), Some(Task::Menu | Task::Switch)) {
            moved |= coach.reach(Task::Switch);
        }

        moved
    }
}

/// `codehead tutorial [--check] <spec json>`.
pub(crate) fn run(args: &[String]) -> ! {
    let check = args.first().is_some_and(|arg| arg == "--check");
    let arg = args.iter().find(|arg| arg.starts_with('{')).map(String::as_str);
    let spec: Spec = arg
        .and_then(|arg| serde_json::from_str(arg).ok())
        .unwrap_or_else(|| crate::infra::terminal::fail("codehead tutorial: spec json required", 2));

    if spec.crew.is_empty() {
        crate::infra::terminal::fail("codehead tutorial: 0 agents", 2);
    }

    let code = match world(&spec.crew) {
        Ok(world) => {
            let code = if check {
                headless(&world.main, &world.repo, &spec, &world.root)
            } else {
                // after the env moved to the sandbox: it watches the threads dir of there
                crate::infra::watch::start();
                crate::infra::terminal::catch_signals();
                show(&world.main, &world.seeded, &world.repo, &spec, &world.root)
            };

            world.close();
            code
        }
        Err(error) => {
            eprintln!("tutorial: {error}");
            BACK
        }
    };

    std::process::exit(code)
}

/// The sandbox of 1 process: its dirs, its 2 threads, its git repo.
pub(crate) struct World {
    pub(crate) root: std::path::PathBuf,
    run: std::path::PathBuf,
    /// The thread of the tutorial.
    pub(crate) main: String,
    /// The 2nd thread: a finished fix.
    pub(crate) seeded: String,
    pub(crate) repo: std::path::PathBuf,
}

impl World {
    /// The hosts stopped, the dirs deleted.
    pub(crate) fn close(&self) {
        for thread in store::all() {
            let _ = crate::engine::client::send_within(&thread.id, &json!({"op": "stop"}), Duration::from_secs(2));
        }

        std::thread::sleep(Duration::from_millis(300));
        let _ = std::fs::remove_dir_all(&self.root);
        let _ = std::fs::remove_dir_all(&self.run);
    }
}

/// The sandbox with CREW as scripted agents, this process's env moved into it: the owner's data stays untouched.
pub(crate) fn world(crew: &[Member]) -> Result<World, String> {
    // the owner's look before the env moves to the sandbox
    let look =
        crate::infra::config::read_layers(&crate::infra::config::path()).map_or_default(|layers| layers.merged());

    sweep();
    let root = sandbox_root(std::process::id());
    let _ = std::fs::remove_dir_all(&root);
    let run = run_dir(std::process::id());

    // `/tmp` is the agents' too: a dir or link planted at the name stops the tutorial, it is never followed
    new_private_dir(&root)
        .and_then(|()| std::fs::create_dir(root.join("home")))
        .map_err(|error| format!("{}: {error}", root.display()))?;

    // 1 thread at this point: 0 other thread reads the env. HOME too: drafts, seen marks, snapshots stay in the sandbox
    unsafe {
        std::env::set_var("HOME", root.join("home"));
        std::env::set_var("CODEHEAD_DRAFTS", root.join("home/drafts"));
        std::env::set_var("CODEHEAD_RUN", &run);
        std::env::set_var("CODEHEAD_HOME", root.join("data"));
        std::env::set_var("XDG_CONFIG_HOME", root.join("config"));
        std::env::set_var("CODEHEAD_CONFIG", root.join("config/codehead.toml"));
        std::env::set_var("CODEHEAD_HOME_REPO", root.join("home-repo"));

        // the mocks (IDE, browser, GitHub): on, for the sandbox repo
        std::env::set_var("CODEHEAD_TUTORIAL", root.join("hello"));
        std::env::set_var("CODEHEAD_AGENT", "");
        std::env::set_var("CODEHEAD_REPO", "");
        std::env::remove_var("CODEHEAD_NOTES");
        std::env::remove_var(crate::engine::auth::TOKEN_VAR);
    }

    let (main, seeded, repo) = sandbox(&root, &look, crew)?;

    Ok(World {
        root,
        run,
        main,
        seeded,
        repo,
    })
}

/// DIR made new, mode 0700: Err when anything is there.
fn new_private_dir(dir: &std::path::Path) -> std::io::Result<()> {
    use std::os::unix::fs::DirBuilderExt;

    std::fs::DirBuilder::new().mode(0o700).create(dir)
}
