use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;

use super::{Row, TrackersTab, text_index};
use crate::infra::trackers::Kind;
use crate::ui::theme;

const LABEL_WIDTH: usize = 16;

impl TrackersTab {
    pub(crate) fn draw(&mut self, frame: &mut Frame, area: Rect, active: bool) {
        self.hits.clear();

        let Some(repo) = self.repo.clone() else {
            let line = Line::styled("0 git repo: pick a repo on the task screen", theme::muted());

            frame.render_widget(Paragraph::new(line), area);
            return;
        };

        let name = repo
            .file_name()
            .map_or_default(|name| name.to_string_lossy().to_string());
        let row_of = |y: u16| Rect { y, height: 1, ..area };

        super::super::group_head(
            frame,
            Some(row_of(area.y)),
            Some(row_of(area.y + 1)),
            "TRACKER",
            &format!("issues of {name}: .codehead/tracker.toml · status back: start, PR, merge"),
        );

        let last = area.bottom().saturating_sub(1);
        let rows = (area.y + 3..last).zip(self.rows().into_iter().enumerate());

        for (y, (i, row)) in rows {
            self.draw_row(frame, row_of(y), row, active && i == self.cursor);
            self.hits.push((row_of(y), i));
        }

        let style = if self.error {
            theme::text().fg(theme::pal().error())
        } else {
            theme::muted()
        };

        frame.render_widget(
            Paragraph::new(Line::styled(self.note.clone(), style)),
            row_of(area.bottom().saturating_sub(1)),
        );
    }

    fn draw_row(&mut self, frame: &mut Frame, area: Rect, row: Row, selected: bool) {
        let label = format!(" {:<width$}", label(row, self.kind), width = LABEL_WIDTH - 1);
        let label_style = if selected { theme::pill() } else { theme::text() };
        let value = Rect {
            x: area.x + LABEL_WIDTH as u16,
            width: area.width.saturating_sub(LABEL_WIDTH as u16),
            ..area
        };

        frame.render_widget(Paragraph::new(Span::styled(label, label_style)), area);

        if let Some(i) = text_index(row) {
            self.texts[i].render(frame, value, selected && self.editing);
            return;
        }

        frame.render_widget(Paragraph::new(self.value_line(row, selected)), value);
    }

    fn value_line(&self, row: Row, selected: bool) -> Line<'static> {
        let (text, hint) = match row {
            Row::Kind => (
                self.kind.map_or("none", Kind::label).to_string(),
                "←→ enter: GitHub (gh), GitLab (glab), Linear (API key)",
            ),
            Row::Status => (
                if self.status { "on" } else { "off" }.to_string(),
                "start → started, PR → review + PR link, merge → done",
            ),
            Row::Key if self.editing && selected => {
                ("•".repeat(self.secret.chars().count()), "enter: into the keychain")
            }
            Row::Key if self.has_key == Some(true) => ("stored".to_string(), "enter: replace · $LINEAR_API_KEY wins"),
            _ => ("not set".to_string(), "enter: type the key · or $LINEAR_API_KEY"),
        };

        Line::from(vec![
            Span::styled(format!("{text}  "), theme::text()),
            Span::styled(hint, theme::muted()),
        ])
    }
}

fn label(row: Row, kind: Option<Kind>) -> &'static str {
    let labels = kind == Some(Kind::Linear);

    match row {
        Row::Kind => "kind",
        Row::Status => "status back",
        Row::Team => "team",
        Row::Started if labels => "started state",
        Row::Review if labels => "review state",
        Row::Done if labels => "done state",
        Row::Started => "started label",
        Row::Review => "review label",
        Row::Done => "done label",
        Row::Key => "Linear API key",
    }
}
