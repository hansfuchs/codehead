//! Before a thread starts: the editor's unsaved edits. Agents read the disk, so the owner saves
//! them or starts nothing.

use super::{App, Frame, KeyCode, KeyEvent, KeyModifiers, Line, Modifier, Paragraph, Rect, Span, theme};
use crate::domain::naming::counted;
use crate::domain::threads;
use crate::features::code::{self, Known};
use ratatui::layout::Margin;
use std::path::Path;
use std::sync::mpsc::{Receiver, TryRecvError};

/// The rows of the question.
pub(super) const ROWS: u16 = 6;

#[derive(Default)]
pub(super) enum Unsaved {
    #[default]
    Clear,
    Asking(Receiver<Known>),
    /// The question: the files; None: this editor can't tell.
    Question(Option<Vec<String>>),
    Saving(Receiver<Option<Vec<String>>>),
}

impl App {
    /// The editor works on the repo of the task: is something in it not on the disk? True: the
    /// start waits for the answer.
    pub(super) fn asks_unsaved(&mut self) -> bool {
        let dir = self.code_tab.dir.clone();
        if !code::live(&dir) || threads::repo_root(&dir) != self.cfg.repo {
            return false;
        }

        let Some(asked) = code::with(&dir, |session| session.know()) else {
            return false;
        };

        self.unsaved = asked.map_or(Unsaved::Question(None), Unsaved::Asking);

        true
    }

    pub(super) fn unsaved_question(&self) -> bool {
        matches!(self.unsaved, Unsaved::Question(_))
    }

    pub(super) fn drop_unsaved_question(&mut self) {
        self.unsaved = Unsaved::Clear;
    }

    /// The editor's answers. True: something on screen changed.
    pub(super) fn poll_unsaved(&mut self) -> bool {
        let answer = match &self.unsaved {
            Unsaved::Asking(asked) => asked.try_recv().map(|known| known.unsaved),
            Unsaved::Saving(saved) => saved.try_recv(),
            Unsaved::Clear | Unsaved::Question(_) => return false,
        };

        match answer {
            Err(TryRecvError::Empty) => return false,
            Ok(Some(files)) if files.is_empty() => {
                self.drop_unsaved_question();
                self.start_now();
            }
            Ok(files) => self.ask_about(files),
            Err(TryRecvError::Disconnected) => self.ask_about(None),
        }

        true
    }

    fn ask_about(&mut self, files: Option<Vec<String>>) {
        if let (Unsaved::Saving(_), Some(files)) = (&self.unsaved, &files) {
            self.toast(format!("not saved: {}", names(files)), true);
        }

        self.unsaved = Unsaved::Question(files);
    }

    /// A key while the start waits: enter: save and start, esc: start nothing. False: not waiting,
    /// or codehead's own key.
    pub(super) fn unsaved_key(&mut self, key: KeyEvent) -> bool {
        let quits = key.code == KeyCode::Char('c') && key.modifiers.contains(KeyModifiers::CONTROL);
        if quits || matches!(self.unsaved, Unsaved::Clear) || self.overlays.modal.is_some() {
            return false;
        }

        match key.code {
            KeyCode::Esc => self.drop_unsaved_question(),
            KeyCode::Enter => self.save_and_start(),
            _ => return code::tab_key(&key, super::MAIN_TABS.len()).is_none(),
        }

        self.overlays.last_esc = None;

        true
    }

    fn save_and_start(&mut self) {
        let Unsaved::Question(files) = &self.unsaved else {
            return;
        };

        let saving = files
            .is_some()
            .then(|| code::with(&self.code_tab.dir, |session| session.save()).flatten())
            .flatten();

        // the owner saved by hand: this editor takes 0 question
        let Some(saving) = saving else {
            self.drop_unsaved_question();
            self.start_now();
            return;
        };

        self.unsaved = Unsaved::Saving(saving);
    }

    /// The question in AREA (`ROWS` rows).
    pub(super) fn draw_unsaved(&self, frame: &mut Frame, area: Rect) {
        let Unsaved::Question(files) = &self.unsaved else {
            return;
        };

        let (title, detail, yes) = wording(files.as_deref());
        let title_style = theme::fg(theme::pal().yellow).add_modifier(Modifier::BOLD);
        let pill = theme::pill().add_modifier(Modifier::BOLD);

        let lines = vec![
            Line::styled(title, title_style),
            Line::styled(detail, theme::muted()),
            Line::default(),
            Line::from(vec![
                Span::styled(" enter ", pill),
                Span::styled(format!(" {yes}"), theme::bold()),
                Span::styled(" · ", theme::muted()),
                Span::raw("esc "),
                Span::styled("start nothing", theme::muted()),
            ]),
        ];

        frame.render_widget(super::Clear, area);
        frame.render_widget(Paragraph::new("").style(theme::panel()), area);
        frame.render_widget(
            Paragraph::new(lines).style(theme::panel()),
            area.inner(Margin::new(2, 1)),
        );
    }
}

/// The question's box in the middle of the full form.
pub(super) fn over(body: Rect) -> Rect {
    body.centered(
        ratatui::layout::Constraint::Length(56),
        ratatui::layout::Constraint::Length(ROWS),
    )
}

fn wording(files: Option<&[String]>) -> (String, String, &'static str) {
    let Some(files) = files else {
        return (
            "Are your files saved?".into(),
            "Agents read the disk, this editor can't tell.".into(),
            "saved, start",
        );
    };

    let (verb, yes) = match files.len() {
        1 => ("has", "save it and start"),
        2 => ("have", "save both and start"),
        _ => ("have", "save all and start"),
    };

    (
        format!("{} {verb} unsaved edits", counted(files.len(), "file")),
        names(files),
        yes,
    )
}

/// `landed_main.rs · mod.rs · +2`.
fn names(files: &[String]) -> String {
    let mut shown: Vec<String> = files
        .iter()
        .take(2)
        .map(|file| {
            let name = Path::new(file).file_name();

            name.map_or_else(|| file.clone(), |name| name.to_string_lossy().into_owned())
        })
        .collect();

    if files.len() > 2 {
        shown.push(format!("+{}", files.len() - 2));
    }

    shown.join(" · ")
}
