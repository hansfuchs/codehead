//! The spaces screen: the 2 shipped spaces (work, personal) with the login of each, or 0 spaces.
//! A real run writes them on enter; skip removes the shipped files the owner never edited.

use std::path::PathBuf;

use ratatui::crossterm::event::{KeyCode, KeyEvent};
use ratatui::text::{Line, Span};

use super::{HOME_CHOICES, HomeChoice, Screen, Wizard, at};
use crate::domain::spaces::{self, file};
use crate::ui::theme;

pub(super) struct SpacesState {
    /// 0: the shipped spaces, 1: skip.
    pub(super) choice: usize,
    /// Where the spaces go (tests: a temp dir).
    pub(super) dir: PathBuf,
    /// The machine's accounts as subscription keys (`claude@work`).
    accounts: Vec<String>,
    /// `personal · work`: the logins go in FOUND only.
    pub(super) shipped: String,
    /// The logins found per space: `claude a@example.com → work`, or how to add 1.
    found: String,
}

impl SpacesState {
    pub(super) fn detect() -> Self {
        Self::in_dir(spaces::dir(), spaces::accounts())
    }

    pub(super) fn in_dir(dir: PathBuf, accounts: Vec<String>) -> Self {
        let logins: Vec<(&str, Option<(String, String)>)> = spaces::shipped(&accounts)
            .into_iter()
            .map(|(id, _, keys)| (id, login(id, &keys)))
            .collect();
        let shipped: Vec<&str> = logins.iter().map(|(id, _)| *id).collect();

        let found: Vec<String> = logins
            .iter()
            .filter_map(|(id, found)| {
                found
                    .as_ref()
                    .map(|(harness, email)| format!("{harness} {email} → {id}"))
            })
            .collect();

        Self {
            choice: 0,
            dir,
            accounts,
            shipped: shipped.join(" · "),
            found: if found.is_empty() {
                "0 logins · sign in at settings › spaces".into()
            } else {
                found.join(" · ")
            },
        }
    }

    fn choices(&self) -> [String; 2] {
        [
            format!("2 spaces: {}", self.shipped),
            "skip: 0 spaces, every agent reaches every repo".into(),
        ]
    }

    /// What a real run does, 1 line.
    pub(super) fn plan(&self) -> String {
        let dir = crate::infra::paths::tilde(&self.dir);

        if self.choice == 0 {
            format!("spaces: {}, {dir}/<id>.toml", self.shipped)
        } else {
            format!("spaces: 0 ({dir}: the shipped files go, edited ones stay)")
        }
    }

    /// The choice into the spaces dir: the shipped files, or 0 shipped file left.
    pub(super) fn apply(&self) -> Result<(), String> {
        if self.choice == 0 {
            return spaces::seed(&self.dir, &self.accounts);
        }

        std::fs::create_dir_all(&self.dir).map_err(|error| format!("{}: {error}", self.dir.display()))?;

        let untouched = spaces::shipped(&[])
            .into_iter()
            .map(|(id, _, _)| id)
            .filter(|id| file::untouched_seed(&self.dir, id));

        for id in untouched {
            file::remove(&self.dir, id)?;
        }

        Ok(())
    }
}

/// The harness and login e-mail of the 1st of KEYS that has one (space ID: where a claude account
/// keeps it).
fn login(id: &str, keys: &[String]) -> Option<(String, String)> {
    keys.iter()
        .find_map(|key| {
            let identity = crate::engine::accounts::identity(key, id)?;

            Some((crate::engine::accounts::harness_of_key(key).to_string(), identity.email))
        })
        .filter(|(_, email)| !email.is_empty())
}

pub(super) fn key_spaces(wizard: &mut Wizard, key: KeyEvent) {
    // clone: its crew comes from home (the dry run shows the crew screen anyway)
    let clone = HOME_CHOICES[wizard.home_state.home].0 == HomeChoice::Clone && !wizard.dry;
    let next = at(if clone { Screen::Try } else { Screen::Crew });
    let state = &mut wizard.spaces_state;

    match key.code {
        KeyCode::Up => state.choice = 0,
        KeyCode::Down => state.choice = 1,
        KeyCode::Enter if wizard.dry => wizard.go(next),
        KeyCode::Enter => match state.apply() {
            Ok(()) => wizard.go(next),
            Err(error) => wizard.harness_state.note = error,
        },
        _ => {}
    }
}

pub(super) fn draw_spaces(wizard: &Wizard, lines: &mut Vec<Line<'static>>) {
    let state = &wizard.spaces_state;

    for (i, text) in state.choices().into_iter().enumerate() {
        let picked = i == state.choice;

        let spans = vec![
            Span::raw("    "),
            Span::styled(text, if picked { theme::accent_bold() } else { theme::text() }),
        ];

        lines.push(if picked {
            super::draw::focus_line(spans)
        } else {
            Line::from(spans)
        });
    }

    // under the blank row: right under the choices `found:` reads as a 3rd choice
    lines.push(Line::from(""));
    lines.push(Line::styled(format!("    found: {}", state.found), theme::muted()));

    let why = if state.choice == 0 {
        "    a thread reaches the folders, logins, GitHub of its space only."
    } else {
        "    settings › spaces adds 1 later."
    };

    lines.push(Line::from(Span::styled(why, theme::muted())));
}
