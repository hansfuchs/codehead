//! The app tab: codehead's own screens, menus and dropdowns on a mock world. 0 copies: the lab
//! compiles codehead's files (main.rs), a scene = a real screen + the keys that lead to its state.
//! The world: the tutorial's sandbox (`screens::tutorial::view::world`: a temp dir with data,
//! config, a git repo, scripted agents, a mock PR), the owner's threads and settings untouched.

use std::collections::VecDeque;
use std::time::{Duration, Instant};

use ratatui::backend::Backend;
use ratatui::crossterm::event::{Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use ratatui::crossterm::terminal;
use ratatui::layout::Rect;
use ratatui::Terminal;

use crate::engine::store::{self, Kind};
use crate::screens::application::{Args, configuration};
use crate::screens::quick_menu::Home;
use crate::screens::start_screen::{App as Start, Outcome};
use crate::screens::thread_view::{Exit, Peek, run_with};
use crate::screens::tutorial::Member;
use crate::screens::tutorial::view::{World, world};

/// What a scene opens: the start screen, or the view of a thread of the world.
#[derive(Clone, Copy, PartialEq)]
pub enum On {
    Start,
    /// The thread of the crew: scripted agents answer.
    Crew,
    /// The finished thread: a stream with every kind of row.
    Done,
}

/// A page of the app tab: the keys typed into ON lead to the state it shows.
pub struct Scene {
    pub path: &'static str,
    pub on: On,
    pub keys: &'static str,
}

const fn scene(path: &'static str, on: On, keys: &'static str) -> Scene {
    Scene { path, on, keys }
}

/// Keys: names split by spaces (`f2 down ctrl+p enter`), `type:text` types TEXT (`_`: a space).
pub static SCENES: &[Scene] = &[
    scene("app/screens/new", On::Start, "f1"),
    scene("app/screens/threads", On::Start, "f2"),
    scene("app/screens/merge", On::Start, "f3"),
    scene("app/screens/agents", On::Start, "f4"),
    scene("app/screens/settings", On::Start, "f5"),
    scene("app/screens/thread", On::Done, ""),
    scene("app/screens/crew", On::Crew, ""),
    scene("app/thread/chat", On::Done, ""),
    scene("app/thread/changes", On::Done, "f2"),
    scene("app/thread/merge", On::Done, "f3"),
    scene("app/thread/files", On::Done, "f4"),
    scene("app/thread/tokens", On::Done, "type:>tokens enter"),
    scene("app/settings/paths", On::Start, "f5 down"),
    scene("app/settings/new-threads", On::Start, "f5 down down"),
    scene("app/settings/thread-view", On::Start, "f5 down down down"),
    scene("app/settings/side-jobs", On::Start, "f5 down down down down"),
    scene("app/settings/sandbox", On::Start, "f5 down down down down down"),
    scene("app/settings/sandbox-paths", On::Start, "f5 down down down down down down"),
    scene("app/settings/keys", On::Start, "f5 down down down down down down down"),
    scene("app/settings/colors", On::Start, "f5 down down down down down down down down"),
    scene("app/settings/harnesses", On::Start, "f5 down down down down down down down down down"),
    scene("app/settings/mcp", On::Start, "f5 down down down down down down down down down down"),
    scene("app/settings/shortcuts", On::Start, "f5 down down down down down down down down down down down"),
    scene("app/settings/flows", On::Start, "f5 down down down down down down down down down down down down"),
    scene("app/settings/trackers", On::Start, "f5 down down down down down down down down down down down down down"),
    scene("app/settings/projects", On::Start, "f5 down down down down down down down down down down down down down down"),
    scene("app/menus/quick", On::Start, "ctrl+p"),
    scene("app/menus/task", On::Start, "ctrl+."),
    scene("app/menus/commands", On::Start, "f1 type:>"),
    scene("app/menus/threads", On::Start, "f2 ctrl+."),
    scene("app/menus/thread-quick", On::Done, "ctrl+p"),
    scene("app/menus/thread-actions", On::Done, "ctrl+."),
    scene("app/menus/thread-commands", On::Done, "type:>"),
    scene("app/menus/diff", On::Done, "f2 ctrl+."),
    scene("app/dropdowns/agents", On::Start, "f1 type:@"),
    scene("app/dropdowns/repo", On::Start, "f1 down down enter"),
    scene("app/dropdowns/branch", On::Start, "f1 down down down down enter"),
    scene("app/dropdowns/thread-agents", On::Done, "type:@"),
    scene("app/modals/agent", On::Start, "f4 enter"),
    scene("app/modals/thread", On::Start, "f2 e"),
    scene("app/modals/access", On::Start, "f1 down down down enter"),
];

/// The events of script KEYS.
pub fn events(keys: &str) -> Vec<Event> {
    let press = |code, modifiers| Event::Key(KeyEvent::new(code, modifiers));
    let mut out = Vec::new();

    for token in keys.split_whitespace() {
        if let Some(text) = token.strip_prefix("type:") {
            out.extend(text.chars().map(|ch| press(KeyCode::Char(if ch == '_' { ' ' } else { ch }), KeyModifiers::NONE)));
            continue;
        }

        let mut parts: Vec<&str> = token.split('+').collect();
        let name = parts.pop().unwrap_or_default();
        let modifiers = parts.iter().fold(KeyModifiers::NONE, |all, part| {
            all | match *part {
                "ctrl" => KeyModifiers::CONTROL,
                "alt" => KeyModifiers::ALT,
                "shift" => KeyModifiers::SHIFT,
                _ => KeyModifiers::NONE,
            }
        });

        let code = match name {
            "enter" => KeyCode::Enter,
            "esc" => KeyCode::Esc,
            "tab" => KeyCode::Tab,
            "backtab" => KeyCode::BackTab,
            "up" => KeyCode::Up,
            "down" => KeyCode::Down,
            "left" => KeyCode::Left,
            "right" => KeyCode::Right,
            "space" => KeyCode::Char(' '),
            "backspace" => KeyCode::Backspace,
            _ => match name.strip_prefix('f').and_then(|number| number.parse().ok()) {
                Some(number) => KeyCode::F(number),
                None => KeyCode::Char(name.chars().next().unwrap_or(' ')),
            },
        };
        out.push(press(code, modifiers));
    }
    out
}

/// The crew of the world: the tutorial's roles.
fn crew() -> Vec<Member> {
    [("AMON", "planner", "regi:36 eyes=11", "red"), ("DNA", "builder", "regi:12", "blue"), ("GIGAS", "reviewer", "geo:3", "green")]
        .into_iter()
        .map(|(name, role, avatar, color)| Member { name: name.into(), role: role.into(), harness: "opencode".into(), avatar: avatar.into(), color: color.into() })
        .collect()
}

/// More rows for the finished thread: a thought, a tool run with output, markdown with code.
fn seed(id: &str, agent: &str) {
    let text = |text: &str| Kind::Text { text: text.into() };
    for kind in [
        Kind::Prompt { from: "owner".into(), to: vec![agent.into()], text: "and add a table of the crew to the readme".into() },
        Kind::TurnStart,
        Kind::Thought { text: "the readme has 0 tables. a table with name and role fits.".into() },
        Kind::Tool { id: "l1".into(), name: "Bash".into(), input: serde_json::json!({"command": "ls -la", "description": "list the files"}) },
        Kind::ToolResult { id: "l1".into(), ok: true, output: "README.md\nhello.md".into() },
        text("## plan\n\n1. read `README.md`\n2. add the table\n\n| name | role |\n|---|---|\n| AMON | planner |\n| DNA | builder |\n\n```rust\nfn main() {\n    println!(\"hello, crew\");\n}\n```\n\n> 0 files changed yet."),
    ] {
        let _ = store::append(id, &store::Event::new(Some(agent), kind));
    }
}

/// How a scene's turn ended.
pub enum Turn {
    /// The stage keeps the keys.
    Stay,
    /// The keys go back to the lab's tab bars.
    Leave,
    /// The start screen at this tab: the thread view's menu asked for it.
    Home(Home),
}

pub struct Stage<B: Backend> {
    world: World,
    /// The terminal of a scene: the area below the lab's rows.
    make: fn(Rect) -> Terminal<B>,
    term: Terminal<B>,
    start: Start,
    /// The scene and area in view.
    shown: (String, Rect),
    /// The keys of the scene not typed yet, the time of the next one.
    script: VecDeque<Event>,
    due: Instant,
    /// A thread scene: its 1st frame is on screen.
    previewed: bool,
    home: Option<Home>,
}

/// The time before a scene's 1st key (lists load in the background) and between 2 keys.
const FIRST_KEY: Duration = Duration::from_millis(350);
const NEXT_KEY: Duration = Duration::from_millis(60);

fn new_start(world: &World) -> Start {
    let _ = std::env::set_current_dir(&world.repo);
    let (_, cfg) = configuration(&Args::default());

    Start::new(cfg, "")
}

impl<B: Backend> Stage<B> {
    pub fn new(make: fn(Rect) -> Terminal<B>) -> Result<Stage<B>, String> {
        let world = world(&crew())?;

        seed(&world.seeded, "DNA");
        let _ = std::env::set_current_dir(&world.repo);
        crate::domain::notifications::start();
        crate::infra::watch::start();
        crate::domain::landed::start();

        Ok(Stage {
            start: new_start(&world),
            world,
            make,
            term: make(Rect::default()),
            shown: (String::new(), Rect::default()),
            script: VecDeque::new(),
            due: Instant::now(),
            previewed: false,
            home: None,
        })
    }

    pub fn close(&self) {
        self.world.close();
    }

    /// What the scene in view opens, its keys. A page of the app tab, or an own one:
    /// `start:f2 down`, `done:f2`, `crew:ctrl+p`.
    fn scene(&self) -> Option<(On, &str)> {
        let path = self.shown.0.as_str();

        if let Some(scene) = SCENES.iter().find(|scene| scene.path == path) {
            return Some((scene.on, scene.keys));
        }

        let (on, keys) = path.split_once(':')?;

        Some((match on { "start" => On::Start, "done" => On::Done, "crew" => On::Crew, _ => return None }, keys))
    }

    /// Scene PATH in AREA: a new one (or a new area) starts from its 1st state.
    pub fn show(&mut self, path: &str, area: Rect) {
        if self.shown.0 == path && self.shown.1 == area {
            return;
        }

        self.shown = (path.to_string(), area);
        self.term = (self.make)(area);
        let _ = self.term.clear();
        self.previewed = false;
        self.script = self.scene().map(|(_, keys)| events(keys)).unwrap_or_default().into();
        self.due = Instant::now() + FIRST_KEY;

        if self.scene().is_some_and(|(on, _)| on == On::Start) {
            self.start = new_start(&self.world);

            if let Some(home) = self.home.take() {
                self.script.clear();
                self.start.go_home(&home);
            }
        }
    }

    /// 1 frame of the scene. FOCUS: the keys are the scene's (a thread view: it runs until esc esc).
    pub fn tick(&mut self, focus: bool) -> Turn {
        let Some((on, _)) = self.scene() else { return Turn::Leave };

        if on == On::Start {
            return self.start_tick();
        }

        let id = if on == On::Crew { self.world.main.clone() } else { self.world.seeded.clone() };

        if focus {
            self.previewed = true;
            return self.thread(&id, true);
        }

        if !self.previewed {
            self.previewed = true;
            self.thread(&id, false);
        }

        Turn::Stay
    }

    fn start_tick(&mut self) -> Turn {
        if Instant::now() >= self.due
            && let Some(event) = self.script.pop_front()
        {
            self.due = Instant::now() + NEXT_KEY;
            self.event(event);
        }

        // the plain terminal ($EDITOR, a sign-in): not in the lab
        self.start.suspend = None;
        self.start.tick();

        let _ = self.term.draw(|frame| {
            self.start.draw(frame);
            crate::ui::theme::backdrop(frame.buffer_mut());
        });

        match self.start.outcome.take() {
            None | Some(Outcome::Copy(_)) => Turn::Stay,
            Some(Outcome::Quit) => Turn::Leave,
            Some(Outcome::Resume(worktree)) => {
                let turn = worktree.thread.as_ref().map_or(Turn::Stay, |thread| self.thread(&thread.id.clone(), true));

                self.back_to_start(turn)
            }
            Some(new @ Outcome::New { .. }) => {
                let turn = self.launch(new).map_or(Turn::Stay, |id| self.thread(&id, true));

                self.back_to_start(turn)
            }
        }
    }

    /// The start screen again after a thread view: esc esc there is 1 level back, not the tab bars.
    fn back_to_start(&mut self, turn: Turn) -> Turn {
        let _ = std::env::set_current_dir(&self.world.repo);
        self.start.return_from_thread();
        let _ = self.term.clear();

        match turn {
            Turn::Home(home) => {
                self.start.go_home(&home);
                Turn::Stay
            }
            _ => Turn::Stay,
        }
    }

    /// The form's thread, started as the app starts it (`application::run`), 0 status frame.
    fn launch(&mut self, outcome: Outcome) -> Option<String> {
        use crate::screens::start_screen::start::{Start as Launch, launch, plan};

        let Outcome::New { message, target, agents, flows, projects, title_set, access, device, .. } = outcome else { return None };
        let home = crate::infra::config::home();
        let repo = self.start.cfg.repo.clone().unwrap_or_else(|| home.clone());
        let plan = plan(&repo, &home, &target);
        let start = Launch { repo: &repo, target: &target, message: &message, agents: &agents, flows: &flows, projects: projects.as_deref(), title_set, access: &access, device: device.as_deref() };
        let (thread, _) = launch(&start, &plan, crate::engine::client::start).ok()?;

        self.start.clear_task();
        Some(thread.id)
    }

    /// An event of the terminal for the start screen in view.
    pub fn event(&mut self, event: Event) {
        match event {
            Event::Key(key) if key.kind != KeyEventKind::Release => self.start.key(key),
            Event::Mouse(mouse) => self.start.mouse(mouse),
            Event::Paste(text) => self.start.paste(&text),
            _ => {}
        }
    }

    /// The view of thread ID with the scene's keys typed. STAY: until the owner leaves it (esc
    /// esc, the menu); else until the keys are typed and drawn (the preview). A resize ends it.
    fn thread(&mut self, id: &str, stay: bool) -> Turn {
        let mut id = id.to_string();
        let mut script: VecDeque<Event> = self.scene().filter(|(on, _)| *on != On::Start).map(|(_, keys)| events(keys)).unwrap_or_default().into();

        loop {
            let size = terminal::size().ok();
            let mut due = Instant::now() + FIRST_KEY;

            let mut hook = |_: &Peek, typed: &mut Vec<Event>| {
                if Instant::now() >= due
                    && let Some(event) = script.pop_front()
                {
                    typed.push(event);
                    due = Instant::now() + NEXT_KEY;
                }

                terminal::size().ok() != size || (!stay && script.is_empty() && Instant::now() >= due + FIRST_KEY)
            };

            let Some(thread) = store::load(&id) else { return Turn::Leave };
            let dir = thread.work_dir();
            let _ = std::env::set_current_dir(&dir);

            match run_with(&mut self.term, &id, &dir, &thread.title, None, &id, Some(&mut hook)) {
                Ok(Some(Exit::Open { id: next, .. })) => id = next,
                Ok(Some(Exit::Home(home))) => return Turn::Home(home),
                // the hook: a resize (the lab lays the screen out again) or the preview's end
                Ok(None) => return Turn::Stay,
                _ => return Turn::Leave,
            }
        }
    }

    /// The start screen at HOME next (`show` opens it).
    pub fn go_home(&mut self, home: Home) {
        self.home = Some(home);
    }
}

impl Stage<ratatui::backend::TestBackend> {
    /// The scene's frame as text.
    pub fn dump(&self) -> String {
        let buffer = self.term.backend().buffer();
        let rows = (0..buffer.area.height).map(|y| (0..buffer.area.width).map(|x| buffer[(x, y)].symbol()).collect::<String>().trim_end().to_string());

        rows.collect::<Vec<_>>().join("\n")
    }
}
