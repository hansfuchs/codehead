//! The keys only codehead presses in Helix: it has 0 remote, but a bound key runs a command in
//! every mode, without a word typed into the text. ctrl+alt+shift: 0 owner binds these.

use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

/// How every answer of Helix to codehead starts in its bottom row.
pub(super) const MARK: &str = "codehead";

/// How every answer with a file's name ends: without it Helix cut the name.
pub(super) const END: &str = "·";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Private {
    /// The selection into a file; mode, line and file in the bottom row.
    Place,
    /// The line of the selection's other end.
    OtherEnd,
    /// Mode, line and file. 2 keys in turn: an answer still on the screen is never read twice.
    FileOdd,
    FileEven,
    /// The list of open files.
    Buffers,
    /// Helix's `:` prompt.
    Command,
    Save,
    Reload,
    CloseView,
    Up,
    Down,
    Left,
    Right,
    PageUp,
    PageDown,
    Files,
    NextView,
}

impl Private {
    const ALL: [Self; 17] = [
        Self::Place,
        Self::OtherEnd,
        Self::FileOdd,
        Self::FileEven,
        Self::Buffers,
        Self::Command,
        Self::Save,
        Self::Reload,
        Self::CloseView,
        Self::Up,
        Self::Down,
        Self::Left,
        Self::Right,
        Self::PageUp,
        Self::PageDown,
        Self::Files,
        Self::NextView,
    ];

    /// Its key, the key's name in Helix's config, the command of Helix.
    fn parts(self) -> (KeyCode, &'static str, &'static str) {
        match self {
            Self::Place => (KeyCode::F(12), "F12", ""),
            Self::OtherEnd => (KeyCode::F(11), "F11", ""),
            Self::FileOdd => (KeyCode::F(7), "F7", ""),
            Self::FileEven => (KeyCode::F(6), "F6", ""),
            Self::Buffers => (KeyCode::F(9), "F9", "buffer_picker"),
            Self::Command => (KeyCode::F(10), "F10", "command_mode"),
            Self::Save => (KeyCode::F(8), "F8", ":write-all"),
            Self::Reload => (KeyCode::F(5), "F5", ":reload"),
            Self::CloseView => (KeyCode::F(4), "F4", "wclose"),
            Self::Files => (KeyCode::F(3), "F3", "file_picker"),
            Self::NextView => (KeyCode::F(2), "F2", "rotate_view"),
            Self::Up => (KeyCode::Up, "up", "move_visual_line_up"),
            Self::Down => (KeyCode::Down, "down", "move_visual_line_down"),
            Self::Left => (KeyCode::Left, "left", "move_char_left"),
            Self::Right => (KeyCode::Right, "right", "move_char_right"),
            Self::PageUp => (KeyCode::PageUp, "pageup", "page_up"),
            Self::PageDown => (KeyCode::PageDown, "pagedown", "page_down"),
        }
    }

    pub(super) fn key(self) -> KeyEvent {
        let all = KeyModifiers::CONTROL | KeyModifiers::ALT | KeyModifiers::SHIFT;

        KeyEvent::new(self.parts().0, all)
    }

    /// How the bottom row starts once Helix answered this key.
    pub(super) fn mark(self) -> String {
        format!("{MARK} {}", self.parts().1)
    }

    /// What Helix runs for it in MODE (`n`, `s`, `i`); the selection goes to the file SELECTION.
    fn binding(self, mode: &str, selection: &str) -> toml::Value {
        let mark = self.mark();
        let here = format!(":echo {mark} {mode} %{{cursor_line}} %{{buffer_name}} {END}");

        match self {
            Self::FileOdd | Self::FileEven => here.into(),
            Self::Place => vec![format!(":pipe-to cat > '{selection}'"), here].into(),
            Self::OtherEnd => vec![
                "flip_selections".to_string(),
                format!(":echo {mark} %{{cursor_line}}"),
                "flip_selections".to_string(),
            ]
            .into(),
            _ => self.parts().2.into(),
        }
    }
}

/// CONFIG, a Helix config, with codehead's keys in all 3 modes; None: its `keys` are broken.
pub(super) fn bind(config: &mut toml::Table, selection: &str) -> Option<()> {
    let empty = || toml::Value::Table(toml::Table::new());
    let selection = selection.replace('\'', "'\\''");
    let keys = config.entry("keys").or_insert_with(empty).as_table_mut()?;

    for (name, mode) in [("normal", "n"), ("select", "s"), ("insert", "i")] {
        let bound = keys.entry(name).or_insert_with(empty).as_table_mut()?;

        for private in Private::ALL {
            bound.insert(
                format!("C-A-S-{}", private.parts().1),
                private.binding(mode, &selection),
            );
        }
    }

    Some(())
}
