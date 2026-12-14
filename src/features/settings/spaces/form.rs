//! The new space form: the rows of a space page, then save / cancel; right of it a preview of
//! what the space does. Cancel drops the accounts its sign-ins made and writes 0 file.

use std::path::{Path, PathBuf};

use ratatui::Frame;
use ratatui::crossterm::event::{KeyEvent, MouseEvent};
use ratatui::layout::Rect;
use ratatui::text::{Line, Span};
use ratatui::widgets::{Paragraph, Wrap};

use super::editor::{Editor, FORM_ROWS, Step};
use super::lines::{color, free_subscriptions};
use super::sign_in::{SignIn, account_name};
use crate::domain::spaces::{COLORS, Space, file, load, valid_id};
use crate::engine::accounts;
use crate::ui::theme;

/// The form's width with its preview beside it.
const PREVIEW: u16 = 30;
/// The longest form row: label, focus mark, the color choices.
const ROWS: u16 = 46;

/// How the form ended: the caller goes back where it came from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Exit {
    /// The space ID was written.
    Saved(String),
    Cancelled,
}

pub(crate) struct SpaceForm {
    dir: PathBuf,
    pub(super) editor: Editor,
    pub(super) others: Vec<Space>,
    /// The accounts its sign-ins made: cancel drops them.
    signed: Vec<(String, String)>,
    /// A sign-in to run: the screen suspends for it (`take_sign_in`).
    pub(crate) sign_in: Option<SignIn>,
    waiting: Option<SignIn>,
}

impl SpaceForm {
    /// A new space in DIR, 0 folder.
    pub(crate) fn new(dir: &Path) -> Self {
        Self::new_with_folder(dir, None)
    }

    /// A new space in DIR with FOLDER checked: a repo of 0 space asks for 1, the caller gets
    /// the form's `Exit`.
    pub(crate) fn new_with_folder(dir: &Path, folder: Option<&Path>) -> Self {
        let others = load(dir).unwrap_or_default();
        let color = COLORS
            .iter()
            .find(|color| !others.iter().any(|space| space.color == **color))
            .unwrap_or(&COLORS[0]);
        let space = Space {
            color: (*color).to_string(),
            ..Space::default()
        };

        let mut editor = Editor::new(space, &FORM_ROWS, Vec::new());

        editor.free = free_subscriptions(dir, &others);

        if let Some(folder) = folder {
            editor.add_folder(&folder.display().to_string());
        }

        Self {
            dir: dir.to_path_buf(),
            editor,
            others,
            signed: Vec::new(),
            sign_in: None,
            waiting: None,
        }
    }

    /// The id the name makes: `Work Stuff` → `work-stuff`.
    fn id(&self) -> String {
        let lower = self.editor.space.name.trim().to_lowercase();
        let words: Vec<&str> = lower
            .split(|letter: char| !letter.is_ascii_lowercase() && !letter.is_ascii_digit())
            .filter(|word| !word.is_empty())
            .collect();

        words.join("-")
    }

    pub(crate) fn key(&mut self, key: KeyEvent) -> Option<Exit> {
        let step = self.editor.key(key);

        self.step(step)
    }

    pub(crate) fn mouse(&mut self, event: MouseEvent) -> Option<Exit> {
        let step = self.editor.mouse(event);

        self.step(step)
    }

    pub(crate) fn paste(&mut self, text: &str) {
        self.editor.paste(text);
    }

    fn step(&mut self, step: Step) -> Option<Exit> {
        match step {
            Step::Save => return self.save(),
            Step::Cancel | Step::Back => return Some(self.cancel()),
            Step::SignIn(provider) => self.start_sign_in(provider),
            Step::Renew(key) => self.renew(&key),
            Step::Stay | Step::Changed | Step::Up => {}
        }

        None
    }

    fn start_sign_in(&mut self, provider: &str) {
        let id = self.id();

        if id.is_empty() {
            self.editor
                .error(format!("✕ name first · subscription key = {provider}@<space>"));
            return;
        }

        let others: Vec<&Space> = self.others.iter().chain([&self.editor.space]).collect();

        self.sign_in = Some(SignIn {
            provider: provider.to_string(),
            name: account_name(provider, &id, &others),
            new: true,
        });
    }

    fn renew(&mut self, key: &str) {
        self.sign_in = super::sign_in::renewal(key);
    }

    /// The sign-in the screen takes to run.
    pub(crate) fn take_sign_in(&mut self) -> Option<SignIn> {
        let sign_in = self.sign_in.take()?;

        self.waiting = Some(sign_in.clone());
        Some(sign_in)
    }

    /// The sign-in of NAME of PROVIDER ended (CAUSE: why it failed).
    pub(crate) fn sign_in_ended(&mut self, provider: &str, name: &str, cause: Option<String>) {
        let Some(sign_in) = self
            .waiting
            .take()
            .filter(|sign_in| sign_in.provider == provider && sign_in.name == name)
        else {
            return;
        };

        self.editor.space.id = self.id();

        if self.editor.signed_in(&sign_in, cause, &self.others) {
            self.signed.push((sign_in.provider, sign_in.name));
        }
    }

    /// The space into its file. None: refused, the last row says why.
    fn save(&mut self) -> Option<Exit> {
        let id = self.id();
        let path = self.dir.join(format!("{id}.toml"));

        let refusal = if !valid_id(&id) {
            Some("a name with 1 letter or digit at least".to_string())
        } else if path.exists() {
            Some(format!("space {id} · already there"))
        } else {
            None
        };

        if let Some(refusal) = refusal {
            self.editor.error(format!("✕ {refusal}"));
            return None;
        }

        self.editor.space.id.clone_from(&id);

        let empty = Space {
            id: id.clone(),
            ..Space::default()
        };

        match file::save(&self.dir, &empty, &self.editor.space) {
            Ok(()) => Some(Exit::Saved(id)),
            Err(error) => {
                self.editor.error(format!("✕ {error}"));
                None
            }
        }
    }

    /// 0 file; the accounts the form signed in gone.
    fn cancel(&mut self) -> Exit {
        for (provider, name) in self.signed.drain(..) {
            accounts::drop_account(&provider, &name);
        }

        Exit::Cancelled
    }

    pub(crate) fn draw(&mut self, frame: &mut Frame, area: Rect, active: bool) {
        let head = Rect { height: 1, ..area };

        frame.render_widget(Paragraph::new(Line::styled("new space", theme::accent_bold())), head);

        let wide = area.width >= PREVIEW + 2 + ROWS;
        let rows = Rect {
            y: area.y + 2,
            height: area.height.saturating_sub(2),
            width: if wide { area.width - PREVIEW - 2 } else { area.width },
            ..area
        };

        self.editor.draw(frame, rows, active);

        if wide {
            let side = Rect {
                x: area.right() - PREVIEW,
                width: PREVIEW,
                ..rows
            };

            self.draw_preview(frame, side);
        }
    }

    /// What the space does: who it hides from, what it runs on.
    fn draw_preview(&self, frame: &mut Frame, side: Rect) {
        let space = &self.editor.space;
        let others: Vec<&str> = self.others.iter().map(|other| other.name.as_str()).collect();

        let name = if space.name.trim().is_empty() {
            "new space"
        } else {
            space.name.trim()
        };

        let hides = if others.is_empty() {
            "0 other space".to_string()
        } else {
            others.join(", ")
        };

        let runs = if space.subscriptions.is_empty() {
            Line::styled(
                "0 subscription · agents ask at 1st send",
                theme::fg(theme::pal().attention()),
            )
        } else {
            Line::styled(space.subscriptions.join(", "), theme::text())
        };

        let lines = vec![
            Line::styled("preview", theme::muted()),
            Line::from(""),
            Line::from(vec![
                Span::styled("▪ ", theme::fg(color(&space.color))),
                Span::styled(name.to_string(), theme::accent_bold()),
            ]),
            Line::from(vec![
                Span::styled(format!("{:<9}", "folders"), theme::muted()),
                Span::styled(space.roots.len().to_string(), theme::text()),
            ]),
            Line::from(""),
            Line::styled("hides from", theme::muted()),
            Line::styled(hides, theme::text()),
            Line::from(""),
            Line::styled("runs on", theme::muted()),
            runs,
        ];

        let inner = Rect {
            x: side.x + 1,
            width: side.width.saturating_sub(2),
            ..side
        };

        theme::fill(frame.buffer_mut(), side, theme::section());
        frame.render_widget(Paragraph::new(lines).wrap(Wrap { trim: false }), inner);
    }
}
