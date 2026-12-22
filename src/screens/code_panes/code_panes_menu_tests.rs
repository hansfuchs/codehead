use super::*;
use crate::infra::fixture::temp_dir;
use ratatui::Terminal as Screen;
use ratatui::backend::TestBackend;
use std::path::PathBuf;
use std::time::{Duration, Instant};

const TABS: usize = 4;

/// The panes beside an empty editor; the keys are where the last step put them.
struct Bench {
    dir: PathBuf,
    panes: CodePanes,
    keys: Keys,
    size: (u16, u16),
}

fn draw(panes: &mut CodePanes, frame: &mut ratatui::Frame, keys: Keys, place: &Place) {
    panes.terminals.draw(frame, place);
    panes.draw_over(frame.buffer_mut(), keys, place);
}

impl Bench {
    /// With terminals 1 and 2 as tiles, 3 on its own and current.
    fn new(tag: &str) -> Self {
        let mut bench = Self::empty(tag);

        bench.press(KeyCode::Char('t'), KeyModifiers::CONTROL);
        bench.menu('/');
        bench.menu('+');

        assert_eq!(bench.numbers(), (vec![1, 2, 3], 3, true));

        bench
    }

    fn empty(tag: &str) -> Self {
        let mut bench = Self {
            dir: temp_dir(tag),
            panes: CodePanes::default(),
            keys: Keys::Editor,
            size: (140, 40),
        };

        bench.text();
        bench
    }

    fn run<R>(&mut self, run: impl FnOnce(&mut CodePanes, Keys, &Place) -> R) -> R {
        let place = Place {
            dir: &self.dir,
            pending: false,
            chat: "chat",
        };

        run(&mut self.panes, self.keys, &place)
    }

    fn text(&mut self) -> String {
        let (width, height) = self.size;
        let mut screen = Screen::new(TestBackend::new(width, height)).expect("a screen");

        self.run(|panes, keys, place| {
            panes.place(Rect::new(0, 0, width, height), keys, 10, place);

            screen.draw(|frame| draw(panes, frame, keys, place)).expect("a frame");
        });

        let buf = screen.backend().buffer();
        let rows: Vec<String> = (0..height)
            .map(|y| (0..width).map(|x| buf[(x, y)].symbol()).collect())
            .collect();

        rows.join("\n")
    }

    /// The screen once WORDS are on it: another terminal in a pane fades in.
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

    fn after(&mut self, step: Step) -> Step {
        if let Step::Keys(keys) = &step {
            self.keys = *keys;
        }

        self.text();
        step
    }

    fn press(&mut self, code: KeyCode, modifiers: KeyModifiers) -> Step {
        let step = self.run(|panes, keys, place| panes.key(&KeyEvent::new(code, modifiers), keys, TABS, place));

        self.after(step)
    }

    fn plain(&mut self, code: KeyCode) -> Step {
        self.press(code, KeyModifiers::NONE)
    }

    fn alt(&mut self, letter: char) -> Step {
        self.press(KeyCode::Char(letter), KeyModifiers::ALT)
    }

    /// alt+m, then LETTER.
    fn menu(&mut self, letter: char) -> Step {
        self.alt('m');
        self.plain(KeyCode::Char(letter))
    }

    /// A click on the first cell of WORDS as they are drawn.
    fn click(&mut self, words: &str) -> Step {
        let text = self.until(words);
        let (y, row) = text
            .lines()
            .enumerate()
            .find(|(_, row)| row.contains(words))
            .unwrap_or_else(|| panic!("{words} is not drawn:\n{text}"));
        let before = row.split(words).next().unwrap_or_default();

        let event = MouseEvent {
            kind: MouseEventKind::Down(MouseButton::Left),
            column: before.chars().count() as u16,
            row: y as u16,
            modifiers: KeyModifiers::NONE,
        };

        let step = self.run(|panes, keys, place| panes.mouse(event, keys, place));

        self.after(step)
    }

    fn numbers(&self) -> (Vec<usize>, usize, bool) {
        terminals::with(&self.dir, |all| {
            let numbers = all.all.iter().map(|terminal| terminal.number).collect();

            (numbers, all.current, all.open)
        })
    }

    fn at(&self) -> Option<Item> {
        self.panes.menu.as_ref().map(|menu| menu.at)
    }
}

impl Drop for Bench {
    fn drop(&mut self) {
        terminals::end_in(&self.dir);

        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

#[test]
fn the_pane_shows_each_terminal_on_the_way_and_esc_leaves_all_as_it_was() {
    let mut bench = Bench::new("menu-way");

    bench.alt('m');
    let text = bench.text();

    for row in [
        "c  show the chat",
        "t  hide the terminals",
        "1┌ sh",
        "2└ sh",
        "3  sh",
        "+  new   /  tile   x  end   p  put below",
        "text to the chat",
        "output in the editor",
        "m  all commands",
    ] {
        assert!(text.contains(row), "{row}: {text}");
    }

    assert_eq!(bench.at(), Some(Item::Terminal(3)));

    bench.plain(KeyCode::Up);

    bench.until(" 2 sh ⌄ ");

    assert_eq!(bench.numbers().1, 3);

    bench.plain(KeyCode::Esc);

    bench.until(" 3 sh ⌄ ");

    assert_eq!((bench.at(), bench.keys), (None, Keys::Terminal));

    bench.menu('2');

    assert_eq!((bench.numbers().1, bench.keys), (2, Keys::Terminal));
}

#[test]
fn the_actions_mean_the_terminal_the_cursor_was_on() {
    let mut bench = Bench::new("menu-actions");

    bench.alt('m');
    bench.plain(KeyCode::Up);
    bench.click("x  end");

    assert_eq!(bench.numbers().0, [1, 3]);

    // from the last terminal down to the 2 rows without a letter
    bench.alt('m');

    while bench.at() != Some(Item::Terminal(3)) {
        bench.plain(KeyCode::Down);
    }

    bench.plain(KeyCode::Down);

    assert_eq!(bench.at(), Some(Item::Draft));

    let step = bench.plain(KeyCode::Enter);
    let empty = matches!(&step, Step::Say(line) if line == "Terminal 3 is empty.");

    assert!(
        empty || matches!(&step, Step::Draft(text) if text.starts_with("terminal 3:")),
        "{step:?}"
    );
}

#[test]
fn a_tile_without_room_leaves_the_menu_open_for_a_new_one() {
    let mut bench = Bench::new("menu-room");

    bench.size = (140, 25);
    bench.text();
    bench.menu('/');

    assert!(matches!(bench.menu('/'), Step::Say(line) if line.contains("+ new")));
    assert!(bench.panes.menu_open());

    bench.plain(KeyCode::Char('+'));

    assert_eq!(bench.numbers().0.len(), 5);
    assert!(!bench.panes.menu_open());
}

/// alt is still down after alt+m: a digit is the terminal, the other digits stay tabs.
#[test]
fn alt_digits_are_terminals_first_then_tabs() {
    let mut bench = Bench::new("menu-digits");

    bench.alt('m');
    bench.alt('2');

    assert_eq!((bench.numbers().1, bench.keys), (2, Keys::Terminal));

    bench.alt('m');

    assert_eq!(bench.alt('4'), Step::Pass);
    assert!(!bench.panes.menu_open());
}

#[test]
fn hidden_terminals_stay_hidden_until_one_is_chosen() {
    let mut bench = Bench::new("menu-hidden");

    bench.menu('t');

    assert_eq!((bench.numbers().2, bench.keys), (false, Keys::Editor));

    bench.alt('m');

    assert_eq!(bench.at(), Some(Item::Chat));

    bench.plain(KeyCode::Down);
    bench.plain(KeyCode::Down);

    assert_eq!((bench.at(), bench.numbers().2), (Some(Item::Terminal(1)), false));

    bench.plain(KeyCode::Char('/'));

    assert_eq!((bench.numbers().0.len(), bench.keys), (4, Keys::Terminal));
}

#[test]
fn ctrl_t_in_the_menu_is_the_same_key_as_outside() {
    let mut bench = Bench::new("menu-toggle");

    bench.alt('m');

    assert_eq!(
        bench.press(KeyCode::Char('t'), KeyModifiers::CONTROL),
        Step::Keys(Keys::Editor)
    );
    assert!(!bench.panes.menu_open());
}

#[test]
fn without_terminals_the_menu_has_3_rows_and_every_other_letter_is_a_command() {
    let mut bench = Bench::empty("menu-empty");

    bench.alt('m');

    assert!(!bench.text().contains("tile"));
    assert_eq!(bench.plain(KeyCode::Char('x')), Step::Taken);
    assert_eq!(bench.plain(KeyCode::Char('e')), Step::Letter('e'));
    assert_eq!(bench.alt('m'), Step::Commands);
}

#[test]
fn a_click_on_the_title_opens_the_menu() {
    let mut bench = Bench::new("menu-title");

    bench.click(" 3 sh ⌄ ");

    assert_eq!(bench.at(), Some(Item::Terminal(3)));

    // beside it: closed
    bench.click("        ");

    assert_eq!(bench.at(), None);
}

/// The menu over a shell on a screen of any size: 0 draw outside the body.
#[test]
fn tiny_screens_draw_nothing_outside_the_body() {
    let mut bench = Bench::new("menu-tiny");

    bench.alt('m');

    for width in [1, 3, 5, 8, 20, 60, 97, 98, 118, 140] {
        for height in 1..24 {
            bench.size = (width, height);
            bench.text();
        }
    }
}

#[test]
fn a_refused_new_terminal_changes_nothing() {
    let mut bench = Bench::new("menu-full");

    for _ in 0..6 {
        bench.menu('+');
    }

    bench.press(KeyCode::Char('t'), KeyModifiers::CONTROL);
    bench.alt('m');

    while bench.at() != Some(Item::Terminal(3)) {
        bench.plain(KeyCode::Up);
    }

    assert!(matches!(bench.plain(KeyCode::Char('+')), Step::Say(_)));
    assert!(!bench.run(|panes, _, place| panes.terminals.has_keys(place)));

    bench.plain(KeyCode::Char('x'));

    assert_eq!(bench.numbers().0, [1, 2, 4, 5, 6, 7, 8, 9]);
}

#[test]
fn a_terminal_that_ends_under_the_cursor_passes_x_to_no_other() {
    for down in 0..3 {
        let mut bench = Bench::new("menu-gone");

        bench.menu('2');
        bench.alt('m');

        // on 2, on 3 (it ends too), on 3's draft row
        for _ in 0..down {
            bench.plain(KeyCode::Down);
        }

        let gone = if down == 0 { 2 } else { 3 };

        terminals::with(&bench.dir, |all| all.end(gone));
        bench.plain(KeyCode::Char('x'));

        assert_eq!(bench.numbers().0.len(), 2, "{down}");
        assert!(matches!(bench.at(), Some(Item::Terminal(_))), "{down}");
    }
}

#[test]
fn the_last_terminal_ends_under_the_cursor_and_no_empty_pane_takes_the_keys() {
    let mut bench = Bench::empty("menu-last");

    bench.press(KeyCode::Char('t'), KeyModifiers::CONTROL);
    bench.alt('m');
    terminals::with(&bench.dir, |all| all.end(1));
    bench.text();

    assert_eq!(bench.at(), Some(Item::Terminals));

    bench.plain(KeyCode::Enter);

    assert_eq!((bench.numbers().0, bench.keys), (vec![1], Keys::Terminal));
}

#[test]
fn x_with_hidden_terminals_shows_first_which_one_it_means() {
    let mut bench = Bench::new("menu-unseen");

    bench.menu('t');
    bench.menu('x');

    assert_eq!((bench.numbers().0.len(), bench.at()), (3, Some(Item::Terminal(3))));

    // the row under the last terminal is no terminal
    bench.plain(KeyCode::Down);

    assert_eq!(bench.at(), Some(Item::Draft));

    bench.plain(KeyCode::Char('x'));

    assert_eq!((bench.numbers().0.len(), bench.at()), (3, Some(Item::Terminal(3))));

    bench.plain(KeyCode::Char('x'));

    assert_eq!(bench.numbers().0, [1, 2]);
}
