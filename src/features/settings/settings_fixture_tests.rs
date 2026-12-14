//! What the tests of the settings share: a config file of their own, keys, the drawn rows.

use std::path::PathBuf;

use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind};

use super::{Form, Settings};

/// A directory of its own with a codehead.toml (notes set, 1 alias).
pub(super) fn directory(name: &str) -> PathBuf {
    let directory = std::env::temp_dir().join(format!("codehead-settings-{}-{name}", std::process::id()));

    std::fs::create_dir_all(&directory).unwrap();
    std::fs::write(
        directory.join("codehead.toml"),
        "# config\nnotes = '~/notes'\n[aliases]\ndocs = '~/docs/'\n",
    )
    .unwrap();

    directory
}

pub(super) fn form(name: &str) -> (PathBuf, Form) {
    let directory = directory(name);
    let form = Form::new(directory.join("codehead.toml"));

    (directory, form)
}

pub(super) fn settings(name: &str) -> (PathBuf, Settings) {
    let directory = directory(name);
    let mut settings = Settings::new(directory.join("codehead.toml"));

    settings.spaces = super::spaces::SpacesTab::new(directory.join("spaces"));

    (directory, settings)
}

/// The text of the config file.
pub(super) fn saved(directory: &std::path::Path) -> String {
    std::fs::read_to_string(directory.join("codehead.toml")).unwrap()
}

/// The setting with KEY shows in FORM, with the keys.
pub(super) fn on(form: &mut Form, key: &str) -> usize {
    let at = form.specs.iter().position(|spec| spec.key == key).unwrap();

    form.show(at);

    at
}

/// TEXT typed into FORM, key by key.
pub(super) fn text(form: &mut Form, text: &str) {
    for letter in text.chars() {
        form.key(press(KeyCode::Char(letter)));
    }
}

/// The 1st drawn row with TEXT.
pub(super) fn row_of(rows: &[String], text: &str) -> u16 {
    rows.iter().position(|row| row.contains(text)).unwrap() as u16
}

pub(super) fn press(code: KeyCode) -> KeyEvent {
    KeyEvent::new(code, KeyModifiers::NONE)
}

pub(super) fn ctrl(letter: char) -> KeyEvent {
    KeyEvent::new(KeyCode::Char(letter), KeyModifiers::CONTROL)
}

pub(super) fn click(x: u16, y: u16) -> MouseEvent {
    MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column: x,
        row: y,
        modifiers: KeyModifiers::NONE,
    }
}

fn rows(terminal: &Terminal<TestBackend>) -> Vec<String> {
    let buffer = terminal.backend().buffer();

    (0..buffer.area.height)
        .map(|y| {
            let row: String = (0..buffer.area.width).map(|x| buffer[(x, y)].symbol()).collect();

            row.trim_end().to_string()
        })
        .collect()
}

/// The rows of SETTINGS drawn on a WIDTH x HEIGHT screen, with the keys.
pub(super) fn screen(settings: &mut Settings, width: u16, height: u16) -> Vec<String> {
    let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();

    terminal.draw(|frame| settings.draw(frame, frame.area(), true)).unwrap();

    rows(&terminal)
}

/// The rows of FORM drawn on a WIDTH x HEIGHT screen, with the keys.
pub(super) fn form_screen(form: &mut Form, width: u16, height: u16) -> Vec<String> {
    let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();

    terminal.draw(|frame| form.draw(frame, frame.area(), true)).unwrap();

    rows(&terminal)
}
