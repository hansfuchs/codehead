//! The form's last rows: the start button with its hotkey, the first-run form's "more options",
//! and a warning per picked agent whose harness never signed in on this machine.

use super::{App, Frame, Line, Paragraph, Rect, Span, UnicodeWidthStr, theme};

/// The start hotkey as the terminal sends it: cmd on macOS, else ctrl.
const START_KEY: &str = if cfg!(target_os = "macos") {
    "cmd+enter"
} else {
    "ctrl+enter"
};

impl App {
    pub(super) fn draw_task_start(&mut self, frame: &mut Frame<'_>, area: Rect) {
        let row = Rect {
            height: area.height.min(1),
            ..area
        };
        let start = format!(" {START_KEY} start ");
        let more = "↓ more options";
        let start_w = start.width() as u16;

        let mut spans = vec![
            Span::styled(format!(" {START_KEY}"), theme::accent_bold()),
            Span::styled(" start ", theme::bold()),
        ];

        if self.compose.simple {
            spans.extend([Span::styled("  ", theme::muted()), Span::styled(more, theme::muted())]);
        }

        frame.render_widget(Paragraph::new(Line::from(spans)), row);

        self.preview.regions.start_button = Rect {
            width: start_w.min(row.width),
            ..row
        };

        self.preview.regions.more_button = if self.compose.simple {
            Rect {
                x: row.x + start_w + 2,
                width: (more.width() as u16).min(row.width.saturating_sub(start_w + 2)),
                ..row
            }
        } else {
            Rect::default()
        };

        let Some(warning) = self.login_warning() else {
            return;
        };

        let below = Rect {
            y: area.y + 1,
            height: area.height.saturating_sub(1),
            ..area
        };

        frame.render_widget(
            Paragraph::new(Line::styled(warning, theme::fg(theme::pal().yellow))),
            below,
        );
    }

    /// The 1st picked agent whose harness keeps 0 state under home: it is not signed in.
    pub(super) fn login_warning(&self) -> Option<String> {
        let home = crate::infra::config::home();

        self.compose
            .picks
            .iter()
            .filter_map(|name| self.agent_list.agents.iter().find(|agent| &agent.name == name))
            .filter_map(|agent| crate::engine::harnesses::get(&agent.harness))
            .find(|harness| crate::engine::harnesses::logged_out(harness, &home))
            .map(|harness| {
                format!(
                    " ⚠ {}: 0 login on this machine · run `{}` in a shell first",
                    harness.label, harness.bin
                )
            })
    }
}
