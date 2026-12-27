use super::*;
use crate::infra::fixture::temp_dir;
use ratatui::Terminal as Screen;
use ratatui::backend::TestBackend;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
use ratatui::layout::Position;
use std::time::{Duration, Instant};

/// The pane beside an empty editor.
struct Bench {
    dir: PathBuf,
    pane: Pane,
    size: (u16, u16),
    pending: bool,
    chat: bool,
}

fn draw_on(screen: &mut Screen<TestBackend>, pane: &mut Pane, place: &Place) -> Option<(Position, u8)> {
    let mut cursor = None;

    screen
        .draw(|frame| {
            cursor = pane.draw(frame, place);
            pane.draw_floats(frame.buffer_mut(), place);
        })
        .expect("a frame");

    cursor
}

impl Bench {
    fn new(tag: &str) -> Self {
        Self {
            dir: temp_dir(tag),
            pane: Pane::default(),
            size: (140, 40),
            pending: false,
            chat: false,
        }
    }

    fn run<R>(&mut self, run: impl FnOnce(&mut Pane, &Place) -> R) -> R {
        let place = Place {
            dir: &self.dir,
            pending: self.pending,
            chat: "chat",
        };

        run(&mut self.pane, &place)
    }

    fn drawn(&mut self) -> (Vec<String>, Option<Position>) {
        let (width, height) = self.size;
        let chat = self.chat.then_some(10);

        self.pane.dissolve = Dissolve::default();
        let mut screen = Screen::new(TestBackend::new(width, height)).expect("a screen");

        let cursor = self.run(|pane, place| {
            let body = Rect::new(0, 0, width, height);
            let wants = Wants {
                chat,
                chat_keys: false,
                terminals: pane.open(place),
                terminal_keys: pane.has_keys(place),
                shape: pane.shape(),
            };

            pane.place(layout(body, wants), body, place);
            draw_on(&mut screen, pane, place)
        });

        let buf = screen.backend().buffer();
        let rows = crate::ui::test_screen::rows(buf);

        (rows, cursor.map(|(at, _)| at))
    }

    fn text(&mut self) -> String {
        self.drawn().0.join("\n")
    }

    fn key(&mut self, code: KeyCode, modifiers: KeyModifiers) -> Outcome {
        let outcome = self.run(|pane, place| pane.key(&KeyEvent::new(code, modifiers), place));

        self.drawn();
        outcome
    }

    /// ctrl+t.
    fn toggle(&mut self) -> Outcome {
        self.key(KeyCode::Char('t'), KeyModifiers::CONTROL)
    }

    fn act(&mut self, act: Act) -> Outcome {
        let outcome = self.run(|pane, place| pane.act(act, place));

        self.drawn();
        outcome
    }

    fn plain(&mut self, letter: char) -> Outcome {
        self.key(KeyCode::Char(letter), KeyModifiers::NONE)
    }

    fn mouse(&mut self, kind: MouseEventKind, column: u16, row: u16) -> Outcome {
        let event = MouseEvent {
            kind,
            column,
            row,
            modifiers: KeyModifiers::NONE,
        };

        let outcome = self.run(|pane, place| pane.mouse(event, place));

        self.drawn();
        outcome
    }

    /// A click on the first cell of WORDS as they are drawn.
    fn click(&mut self, words: &str) -> Outcome {
        let rows = self.drawn().0;
        let (y, row) = rows
            .iter()
            .enumerate()
            .find(|(_, row)| row.contains(words))
            .unwrap_or_else(|| panic!("{words} is not drawn:\n{}", rows.join("\n")));
        let before = row.split(words).next().unwrap_or_default();
        let x = before.chars().count() as u16;

        self.mouse(MouseEventKind::Down(MouseButton::Left), x, y as u16)
    }

    fn type_line(&mut self, line: &str) {
        for letter in line.chars() {
            self.plain(letter);
        }

        self.key(KeyCode::Enter, KeyModifiers::NONE);
    }

    fn until(&mut self, words: &str) -> String {
        let started = Instant::now();

        let mut text = self.text();

        while !text.contains(words) {
            assert!(
                started.elapsed() < Duration::from_secs(10),
                "{words} never came:\n{text}"
            );
            std::thread::sleep(Duration::from_millis(20));
            text = self.text();
        }

        text
    }

    fn numbers(&self) -> (Vec<usize>, usize, bool) {
        terminals::with(&self.dir, |all| {
            (
                all.all.iter().map(|terminal| terminal.number).collect(),
                all.current,
                all.open,
            )
        })
    }
}

impl Drop for Bench {
    fn drop(&mut self) {
        terminals::end_in(&self.dir);
    }
}

#[test]
fn ctrl_t_opens_a_shell_that_takes_the_keys_and_goes_back() {
    let mut bench = Bench::new("terminals-open");

    assert_eq!(bench.toggle(), Outcome::Taken);

    bench.type_line("echo $((40+2))");
    let text = bench.until("42");

    assert!(text.contains(" 1 sh ⌄ "), "{text}");
    assert!(text.contains("+ new  ÷ tile  × end  ▂ below  ▸ hide"), "{text}");
    assert!(text.contains("ctrl+t: back to your file"), "{text}");
    assert!(bench.drawn().1.is_some());

    assert_eq!(bench.toggle(), Outcome::Editor);
    assert!(!bench.run(|pane, place| pane.has_keys(place)));
    assert!(bench.text().contains(" 1 sh ⌄ "));
    assert_eq!(bench.plain('x'), Outcome::Pass);
}

#[test]
fn shift_keeps_the_key_for_the_editor() {
    let mut bench = Bench::new("terminals-shift");
    let shifted = KeyModifiers::CONTROL | KeyModifiers::SHIFT;

    assert_eq!(bench.key(KeyCode::Char('T'), shifted), Outcome::Pass);
    assert_eq!(bench.key(KeyCode::Char('t'), shifted), Outcome::Pass);
}

#[test]
fn a_tile_without_room_says_what_to_do_instead() {
    let mut bench = Bench::new("terminals-tiles");

    bench.toggle();
    bench.click("÷ tile");
    bench.click("÷ tile");

    assert_eq!(bench.numbers().0.len(), 3);

    let Outcome::Say(line) = bench.click("÷ tile") else {
        panic!("a 4th tile has no room");
    };

    assert!(line.contains("each keeps 8 lines. + new opens"), "{line}");

    bench.size = (140, 25);
    let text = bench.text();

    assert!(text.contains("1 more"), "{text}");

    assert_eq!(bench.click("1 more"), Outcome::Menu);
    assert_eq!(bench.click(" 3 sh ⌄ "), Outcome::Menu);
}

#[test]
fn a_running_command_is_asked_about_and_an_idle_shell_ends_at_once() {
    let mut bench = Bench::new("terminals-end");

    // macOS: the program without its arguments (`infra::pty::running`)
    let named = if cfg!(target_os = "macos") { "sleep" } else { "sleep 30" };

    bench.toggle();
    bench.type_line("sleep 30");
    let started = Instant::now();

    while terminals::with(&bench.dir, |all| {
        all.at(1)
            .is_none_or(|terminal| terminal.running().as_deref() != Some(named))
    }) {
        assert!(started.elapsed() < Duration::from_secs(10), "sleep never ran");

        std::thread::sleep(Duration::from_millis(20));
    }

    bench.click("× end");
    let text = bench.text();

    assert!(text.contains("end terminal 1"), "{text}");
    assert!(text.contains(&format!("{named} still runs.")), "{text}");

    bench.click("esc keep it");

    assert_eq!(bench.numbers().0, [1]);

    bench.click("× end");

    assert_eq!(bench.key(KeyCode::Enter, KeyModifiers::NONE), Outcome::Editor);
    assert_eq!(bench.numbers(), (vec![], 0, false));

    bench.toggle();

    assert_eq!(bench.click("× end"), Outcome::Editor);
}

#[test]
fn the_lines_go_to_the_chat_as_a_draft() {
    let mut bench = Bench::new("terminals-draft");

    bench.toggle();
    bench.type_line("echo dra''ft");
    bench.until("draft");

    let Outcome::Draft(text) = bench.act(Act::Draft) else {
        panic!("no draft");
    };

    assert!(text.starts_with("terminal 1:\n```\n"), "{text}");
    assert!(text.contains("\ndraft\n"), "{text}");
}

#[test]
fn the_edge_drags_wider_and_the_terminals_go_below() {
    let mut bench = Bench::new("terminals-shape");

    bench.toggle();
    bench.mouse(MouseEventKind::Down(MouseButton::Left), 94, 20);
    bench.mouse(MouseEventKind::Drag(MouseButton::Left), 84, 20);
    bench.mouse(MouseEventKind::Up(MouseButton::Left), 84, 20);

    assert_eq!(bench.pane.layout.panel.width, 56);

    bench.act(Act::Move);
    let text = bench.text();

    assert!(bench.pane.shape().bottom);
    assert!(text.contains("▐ right  ▾ hide"), "{text}");

    bench.size = (90, 40);
    bench.drawn();

    assert!(matches!(bench.act(Act::Move), Outcome::Say(line) if line.contains("98 columns")));
}

#[test]
fn a_click_on_a_title_at_the_bottom_goes_to_its_tile_and_sizes_nothing() {
    let mut bench = Bench::new("terminals-title-click");

    bench.toggle();
    bench.act(Act::Move);
    bench.act(Act::Tile);
    bench.pane.shape = Some(Shape {
        bottom: true,
        ..Shape::default()
    });
    bench.drawn();

    assert_eq!(bench.numbers().1, 2);

    let shape = bench.pane.shape();
    let row = bench.pane.layout.panel.y;

    assert_eq!(
        bench.mouse(MouseEventKind::Down(MouseButton::Left), 30, row),
        Outcome::Taken
    );
    assert_eq!(
        bench.mouse(MouseEventKind::Up(MouseButton::Left), 30, row),
        Outcome::Taken
    );
    assert_eq!(bench.numbers().1, 1);
    assert!(bench.pane.shape() == shape && bench.pane.keys);
}

/// A shell on a screen of any size: 0 draw outside the body.
#[test]
fn tiny_screens_draw_nothing_outside_the_body() {
    let mut bench = Bench::new("terminals-tiny");

    bench.toggle();

    for bottom in [false, true] {
        for (width, height) in sizes() {
            bench.pane.shape = Some(Shape {
                bottom,
                ..Shape::default()
            });
            bench.size = (width, height);
            bench.chat = height % 2 == 0;
            bench.drawn();
        }
    }
}

fn sizes() -> impl Iterator<Item = (u16, u16)> {
    [1, 3, 5, 20, 60, 97, 98, 118, 140]
        .into_iter()
        .flat_map(|width| (1..24).map(move |height| (width, height)))
}

#[test]
fn a_drag_selects_and_a_click_drops_it() {
    let mut bench = Bench::new("terminals-select");

    bench.toggle();
    bench.type_line("echo pic''ked");
    let text = bench.until("  picked");
    let row = text.lines().position(|row| row.contains("  picked")).expect("its row") as u16;
    let selected = |bench: &Bench| terminals::with(&bench.dir, |all| all.now().and_then(terminals::Terminal::selected));

    bench.mouse(MouseEventKind::Down(MouseButton::Left), 96, row);
    bench.mouse(MouseEventKind::Drag(MouseButton::Left), 98, row);

    assert_eq!(selected(&bench).as_deref(), Some("pic"));

    bench.mouse(MouseEventKind::Drag(MouseButton::Left), 96, row);

    assert_eq!(selected(&bench).as_deref(), Some("p"));

    bench.pane.drag = None;
    bench.mouse(MouseEventKind::Down(MouseButton::Left), 97, row);

    assert_eq!(selected(&bench), None);
}

#[test]
fn a_worktree_in_the_making_shows_the_pane_and_starts_the_shell_later() {
    let mut bench = Bench::new("terminals-pending");

    bench.pending = true;
    bench.toggle();
    let text = bench.text();

    assert!(text.contains("The thread's worktree is being made."), "{text}");
    assert!(!text.contains("+ new"), "{text}");
    assert_eq!(bench.numbers().0.len(), 0);

    bench.pending = false;

    assert!(bench.text().contains(" 1 sh ⌄ "));
}

/// Output that comes in during a drag: the selection still starts at the pressed word.
#[test]
fn new_output_moves_the_start_of_a_selection_with_its_text() {
    let mut bench = Bench::new("terminals-select-scroll");

    bench.toggle();
    bench.type_line("echo pic''ked; sleep 1; seq 100 160; echo do''ne");
    let text = bench.until("  picked");
    let row = text.lines().position(|row| row.contains("  picked")).expect("its row") as u16;

    bench.mouse(MouseEventKind::Down(MouseButton::Left), 96, row);
    bench.mouse(MouseEventKind::Drag(MouseButton::Left), 98, row);
    bench.until("  done");
    bench.mouse(MouseEventKind::Drag(MouseButton::Left), 98, 20);

    let picked = terminals::with(&bench.dir, |all| all.now().and_then(terminals::Terminal::selected));

    assert!(
        picked.as_deref().is_some_and(|text| text.starts_with("picked")),
        "{picked:?}"
    );
}
