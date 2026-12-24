use super::{
    CHORE, Coach, Duration, Form, Path, Place, Rect, SEQUENCE_TASK, Spec, Task, Terminal, TerminalOptions, Viewport,
    chrome, json, layout, size, store, wipe,
};
use crate::screens::start_screen::Outcome;

/// A terminal that draws into VIEW only.
fn fixed(view: Rect) -> Option<Terminal<ratatui::backend::CrosstermBackend<crate::ui::frames::Frames>>> {
    let options = TerminalOptions {
        viewport: Viewport::Fixed(view),
    };

    Terminal::with_options(crate::ui::frames::backend(), options).ok()
}

/// The real new-thread form in the frame, a sequence picked. The new thread; None: the terminal failed.
pub(super) fn new_thread(
    top: &mut Terminal<ratatui::backend::CrosstermBackend<crate::ui::frames::Frames>>,
    coach: &mut Coach,
    spec: &Spec,
    repo: &Path,
    root: &Path,
) -> Option<Form> {
    let mut app = tutorial_form(repo, root);
    let mut wh = size();
    let (mut view, mut side) = layout(wh.0, wh.1);
    let mut term = fixed(view)?;
    let (mut last_esc, mut last_ctrl_c) = (None, None);
    let mut dirty = true;

    coach.place = Place::Form;

    loop {
        // a resize: the chrome whole again, a terminal for the new frame (the form keeps its state)
        if size() != wh {
            wh = size();
            (view, side) = layout(wh.0, wh.1);
            wipe(top);
            let _ = top.draw(|frame| chrome(frame, coach, spec.dry, view, side));

            term = fixed(view)?;
        }

        let _ = term.draw(|frame| {
            app.draw(frame);
            crate::ui::theme::backdrop(frame.buffer_mut());
        });

        if coach.see_form(app.form_peek()) || std::mem::take(&mut dirty) {
            let _ = top.draw(|frame| chrome(frame, coach, spec.dry, view, side));
        }

        if let Some(outcome) = app.outcome.take() {
            return Some(match outcome {
                Outcome::New {
                    message,
                    agents,
                    sequences,
                    ..
                } => start_thread(coach, repo, &message, agents, sequences)
                    .map_or(Form::Back, |(id, note)| Form::Started(id, note)),
                _ => Form::Back,
            });
        }

        // an editor on a note / the prompt: not in the tutorial
        let _ = app.suspend.take();

        // Err: a signal or the terminal gone, the tutorial ends
        let Ok(mut batch) = crate::infra::terminal::read_ready(Duration::from_millis(50)) else {
            return Some(Form::Quit);
        };

        if take_skip(&mut batch) {
            dirty |= coach.skip();
        }

        if let Some(form) = batch
            .into_iter()
            .find_map(|(event, _)| form_event(&mut app, &mut last_esc, &mut last_ctrl_c, event))
        {
            return Some(form);
        }

        app.tick();
    }
}

/// F9 out of BATCH: no view and no editor sees it. true: it was there.
pub(super) fn take_skip(batch: &mut Vec<(ratatui::crossterm::event::Event, std::time::Instant)>) -> bool {
    use ratatui::crossterm::event::{Event, KeyCode};

    let all = batch.len();

    batch.retain(|(event, _)| !matches!(event, Event::Key(key) if key.code == KeyCode::F(9) && key.is_press()));

    batch.len() < all
}

fn form_event(
    app: &mut crate::screens::start_screen::App,
    last_esc: &mut Option<std::time::Instant>,
    last_ctrl_c: &mut Option<std::time::Instant>,
    logged: ratatui::crossterm::event::Event,
) -> Option<Form> {
    match logged {
        ratatui::crossterm::event::Event::Key(key) if key.kind != ratatui::crossterm::event::KeyEventKind::Release => {
            // esc esc: back to before (the real form goes to the start screen); ctrl+c ctrl+c: the tutorial ends
            use ratatui::crossterm::event::{KeyCode, KeyModifiers};

            let twice = |last: &mut Option<std::time::Instant>| {
                let hit = last.is_some_and(|at| at.elapsed() < Duration::from_millis(500));

                *last = Some(std::time::Instant::now());
                hit
            };
            if key.code == KeyCode::Esc && twice(last_esc) {
                return Some(Form::Back);
            }

            if key.code == KeyCode::Char('c') && key.modifiers.contains(KeyModifiers::CONTROL) && twice(last_ctrl_c) {
                return Some(Form::Quit);
            }

            app.key(key);
        }
        ratatui::crossterm::event::Event::Mouse(mouse) => app.mouse(mouse),
        ratatui::crossterm::event::Event::Paste(text) => app.paste(&text),
        _ => {}
    }

    None
}

/// The form's new thread, in the sandbox repo. In the sequence quest `CHORE` runs whatever the form says: the quest
/// waits for its end. Its id, a note when the sequence is not the owner's pick.
pub(super) fn start_thread(
    coach: &mut Coach,
    repo: &Path,
    message: &str,
    agents: Vec<String>,
    mut sequences: Vec<(String, String, usize)>,
) -> Option<(String, Option<String>)> {
    let quest = coach.is_done(Task::New) && !coach.is_done(Task::Start);
    let mut to = agents.clone();
    let mut note = None;

    if quest {
        let picked = sequences.into_iter().find(|(_, slug, _)| slug == CHORE);

        let agent = if let Some((agent, ..)) = picked {
            agent
        } else {
            let agent = agents.first()?.clone();

            note = Some(format!("this quest runs the sequence \"{CHORE}\": {agent} has it now"));
            agent
        };

        super::sandbox::write_chore_sequence(repo).ok()?;
        sequences = vec![(agent.clone(), CHORE.to_string(), 0)];
        to = vec![agent];
    }

    let title: String = message.lines().next().unwrap_or("flows").chars().take(60).collect();
    let mut thread = store::Thread::new(&title, message, repo, agents);
    let lib = crate::engine::sequences::Library::load(Some(repo));

    for (agent, slug, at) in sequences {
        if let Some(fl) = lib.sequence(&slug) {
            thread.set_sequence(
                &agent,
                Some(crate::engine::sequences::run::SequenceState::new(
                    fl,
                    &lib,
                    at,
                    crate::engine::now_ms(),
                )),
            );
        }
    }

    thread.save().ok()?;
    let _ = crate::engine::client::call(&thread.id, &json!({"op": "prompt", "to": to, "text": message}));

    if quest {
        coach.reach(Task::Start);
    }

    Some((thread.id, note))
}

fn tutorial_form(repo: &Path, root: &Path) -> crate::screens::start_screen::App {
    let notes = root.join("home-repo/notes");
    let cfg = crate::screens::start_screen::Config {
        notes,
        repo: Some(repo.to_path_buf()),
        cwd: repo.to_path_buf(),
        picks: Vec::new(),
        branch: None,
        prefix: "task".into(),
        copy_mode: false,
        dry: false,
        logs: crate::engine::logs_dir(),
        drafts: crate::domain::drafts::dir(),
        spaces: None,
    };
    let mut app = crate::screens::start_screen::App::new(cfg, "");

    app.go_home(&crate::screens::quick_menu::Home::New);
    app.set_prompt(SEQUENCE_TASK);
    app.focus_agents();

    app
}
