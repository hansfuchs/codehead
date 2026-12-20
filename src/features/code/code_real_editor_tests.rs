//! A real Helix or Neovim of codehead's for a test, and an agent beside it: its news over the same
//! call a host makes.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use ratatui::buffer::Buffer;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::layout::Rect;

use super::claims::{handle, locks, real};
use super::editors::editor_for;
use super::helix_alone;
use super::session::Session;
use crate::engine::editor_link::{Answer, Message, News};

pub(super) const AREA: Rect = Rect::new(0, 0, 100, 24);

/// An editor of codehead's on `a.txt`, with `b.txt` open behind it.
pub(super) struct Open {
    pub dir: PathBuf,
    agent: &'static str,
}

impl Drop for Open {
    fn drop(&mut self) {
        let mut all = super::sessions();
        let at = all.iter().position(|session| session.root() == self.dir);
        let session = at.map(|at| all.remove(at));

        drop(all);

        if let Some(session) = session {
            session.stop(false);
        }
    }
}

pub(super) fn lines() -> String {
    (1..40)
        .map(|line| format!("line {line}"))
        .collect::<Vec<_>>()
        .join("\n")
        + "\n"
}

fn open(bin: &'static str, name: &str) -> Option<Open> {
    let dir = real(&crate::infra::fixture::temp_dir(&format!("claims-{bin}-{name}")));

    std::fs::write(dir.join("a.txt"), lines()).unwrap();
    std::fs::write(dir.join("b.txt"), lines()).unwrap();

    let editor = editor_for(bin, &dir, Some((Path::new("a.txt"), 5)))?;
    let (mut editor, worn) = super::helix_theme::dress(editor, dir.join("owner.toml"));

    if bin == "hx" {
        editor.argv.push("b.txt".into());
    } else {
        editor.argv.extend(["-c".into(), "badd b.txt".into(), "-n".into()]);
    }

    let homes = ["XDG_CONFIG_HOME", "XDG_STATE_HOME", "XDG_DATA_HOME", "XDG_CACHE_HOME"];

    editor.argv.splice(
        0..0,
        std::iter::once("env".to_string()).chain(homes.map(|home| format!("{home}={}", dir.display()))),
    );

    let mut session = Session::start(&dir, editor, AREA.width, AREA.height).expect("a pty");

    session.worn = worn;
    super::sessions().push(session);

    let open = Open { dir, agent: "KIRA" };

    open.until("line 5");

    Some(open)
}

impl Open {
    pub(super) fn with<R>(&self, run: impl FnOnce(&mut Session) -> R) -> R {
        let mut all = super::sessions();
        let session = all
            .iter_mut()
            .find(|session| session.root() == self.dir)
            .expect("the editor");

        run(session)
    }

    pub(super) fn screen(&self) -> String {
        let mut buf = Buffer::empty(AREA);

        self.with(|session| session.draw(&mut buf, AREA));

        (0..AREA.height)
            .map(|y| (0..AREA.width).map(|x| buf[(x, y)].symbol()).collect::<String>() + "\n")
            .collect()
    }

    /// The screen once it shows TEXT.
    pub(super) fn until(&self, text: &str) -> String {
        let started = Instant::now();
        let mut screen = self.screen();

        while !screen.contains(text) && started.elapsed() < Duration::from_secs(8) {
            std::thread::sleep(Duration::from_millis(20));
            screen = self.screen();
        }

        screen
    }

    pub(super) fn press(&self, key: KeyEvent) {
        self.with(|session| session.key(key));
    }

    pub(super) fn types(&self, keys: &str) {
        for typed in keys.chars() {
            let code = Some(typed)
                .filter(|typed| *typed != '^')
                .map_or(KeyCode::Esc, KeyCode::Char);

            self.press(KeyEvent::new(code, KeyModifiers::NONE));
        }
    }

    pub(super) fn file(&self, name: &str) -> PathBuf {
        self.dir.join(name)
    }

    pub(super) fn tell(&self, news: News) -> Answer {
        handle(Message {
            thread: self.dir.display().to_string(),
            agent: self.agent.into(),
            news,
        })
    }

    pub(super) fn claim(&self, name: &str) -> Answer {
        self.tell(News::Claim { file: self.file(name) })
    }

    /// The agent's edit of NAME, as a host reports it.
    pub(super) fn edit(&self, name: &str, from: &str, to: &str) {
        let file = self.file(name);
        let text = std::fs::read_to_string(&file).unwrap().replacen(from, to, 1);

        std::fs::write(&file, text).unwrap();
        self.tell(News::Edited { file });
    }

    pub(super) fn done(&self, name: &str) {
        self.tell(News::Done { file: self.file(name) });
    }

    /// NAME saved by the editor of BIN.
    pub(super) fn save(&self, bin: &str) {
        self.types("^:w");
        self.press(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
        std::thread::sleep(Duration::from_millis(if bin == "hx" { 500 } else { 300 }));
    }

    pub(super) fn unlocked(&self, name: &str) -> bool {
        let started = Instant::now();
        let file = self.file(name);

        let waits = || {
            !locks().locked_in(&file).is_empty() || locks().guards(&self.dir) || !self.with(|session| session.settled())
        };

        while waits() && started.elapsed() < Duration::from_secs(6) {
            std::thread::sleep(Duration::from_millis(20));
        }

        !waits()
    }
}

pub(super) fn pause() {
    std::thread::sleep(Duration::from_millis(300));
}

/// Runs TEST with Helix and with Neovim, each if this machine has it.
pub(super) fn with_both(name: &str, test: impl Fn(&'static str, &Open)) {
    let _alone = helix_alone();

    for bin in ["hx", "nvim"] {
        if let Some(open) = open(bin, name) {
            test(bin, &open);
        }
    }
}
