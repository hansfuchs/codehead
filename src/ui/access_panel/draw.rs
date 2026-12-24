use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Borders, Clear, Paragraph};
use unicode_width::UnicodeWidthStr;

use super::{Level, Panel, name_of};
use crate::ui::theme;

/// Columns of the name column.
const NAME_W: usize = 20;

impl Panel {
    /// The panel centered in AREA.
    pub(crate) fn draw(&mut self, frame: &mut Frame, area: Rect) {
        let width = area.width.saturating_sub(4).min(92);
        let message = self.error.is_some() || self.note.is_some();
        let spaces = u16::from(self.other_spaces.is_some());
        let lines = 4 + spaces + self.fixed.len() as u16 + self.paths.len() as u16 + 1 + u16::from(message);
        let height = (lines + 2).min(area.height.saturating_sub(2));
        let panel = Rect {
            x: area.x + area.width.saturating_sub(width) / 2,
            y: area.y + area.height.saturating_sub(height) / 3,
            width,
            height,
        };

        frame.render_widget(Clear, panel);

        let hints = if self.adding.is_some() {
            " enter: add · esc: cancel "
        } else if self.repo.is_some() {
            " ↑↓: move · space: level · d: default · r: repo default · enter: save · esc: cancel "
        } else {
            " ↑↓: move · space: level · d: default · enter: save · esc: cancel "
        };

        let block = Block::new()
            .borders(Borders::ALL)
            .border_type(BorderType::Plain)
            .border_style(theme::accent())
            .title(Span::styled(
                format!(" sandbox access · {} ", self.title),
                theme::accent_bold(),
            ))
            .title_bottom(theme::frame_hints(hints, panel.width))
            .style(theme::text());
        let inner = block.inner(panel);

        frame.render_widget(block, panel);
        self.rows.clear();
        draw_rows(self, frame, inner);
    }
}

fn draw_rows(panel: &mut Panel, frame: &mut Frame, inner: Rect) {
    let mut y = inner.y;
    let width = inner.width as usize;
    let row_at = |y: u16| Rect { y, height: 1, ..inner };
    let template = panel.template();
    let template_line = Line::from(vec![
        Span::styled(pad(" template", NAME_W), theme::muted()),
        Span::styled(format!("◂ {} ▸", template.name()), theme::bold()),
        Span::styled(format!("  {}", template.help()), theme::muted()),
    ]);

    draw_row(panel, frame, row_at(y), template_line, 0);

    if let Some(line) = other_spaces_line(panel) {
        y += 1;
        frame.render_widget(Paragraph::new(line), row_at(y));
    }

    y += 2;

    let message = match (panel.error.clone(), panel.note.clone()) {
        (Some(error), _) => Some((error, Style::default().fg(theme::pal().red))),
        (None, Some(note)) => Some((note, theme::muted())),
        (None, None) => None,
    };

    let rows = path_rows(panel, width);
    let room = usize::from(inner.bottom().saturating_sub(y + u16::from(message.is_some())));
    let at = rows.iter().position(|(index, _)| *index == Some(panel.cursor));
    let top = at.map_or(0, |at| (at + 1).saturating_sub(room));

    for (index, line) in rows.into_iter().skip(top).take(room) {
        match index {
            Some(index) if index == panel.add_row() => draw_add_row(panel, frame, row_at(y)),
            Some(index) => draw_row(panel, frame, row_at(y), line, index),
            None => frame.render_widget(Paragraph::new(line), row_at(y)),
        }

        y += 1;
    }

    if let Some((text, style)) = message
        && y < inner.bottom()
    {
        frame.render_widget(Paragraph::new(Span::styled(format!(" {text}"), style)), row_at(y));
    }
}

/// The rows under the template with their cursor index: the thread's repos, the paths, a blank row, the add row.
fn path_rows(panel: &Panel, width: usize) -> Vec<(Option<usize>, Line<'static>)> {
    let fixed = panel
        .fixed
        .iter()
        .map(|dir| (None, path_line(dir, Level::Write, "this thread's repo", width, false)));

    let paths = panel.paths.iter().enumerate().map(|(i, path)| {
        let (level, from) = panel.level_of(path);

        (Some(i + 1), path_line(path, level, from, width, from == "this thread"))
    });

    fixed
        .chain(paths)
        .chain([(None, Line::default()), (Some(panel.add_row()), Line::default())])
        .collect()
}

fn draw_add_row(panel: &mut Panel, frame: &mut Frame, row: Rect) {
    let add = panel.add_row();

    if let Some(input) = panel.adding.as_mut() {
        input.render(frame, row, true);
        return;
    }

    draw_row(
        panel,
        frame,
        row,
        Line::from(Span::styled(" + add a path", theme::muted())),
        add,
    );
}

/// LINE in ROW, the cursor's row marked, ROW a click target for cursor index INDEX.
fn draw_row(panel: &mut Panel, frame: &mut Frame, row: Rect, line: Line<'static>, index: usize) {
    frame.render_widget(Paragraph::new(line), row);

    if panel.cursor == index && panel.adding.is_none() {
        theme::cursor_row(frame.buffer_mut(), row);
    }

    panel.rows.push((row, index));
}

/// A path row: the name, the path, the level (OWN: the thread's own rule, bold) and its source.
fn path_line(path: &std::path::Path, level: Level, from: &str, width: usize, own: bool) -> Line<'static> {
    let shown = crate::infra::paths::tilde(path);
    let tail = format!("{:<6}  {from} ", level.name());
    let room = width.saturating_sub(NAME_W + tail.width() + 1);

    let shown = if shown.width() > room {
        let keep: String = shown.chars().rev().take(room.saturating_sub(1)).collect();

        format!("…{}", keep.chars().rev().collect::<String>())
    } else {
        shown
    };

    let gap = width.saturating_sub(NAME_W + shown.width() + tail.width());
    let mut style = Style::default().fg(match level {
        Level::Write => theme::pal().green,
        Level::Read => theme::pal().yellow,
        Level::Hidden => theme::pal().red,
    });

    if own {
        style = style.add_modifier(Modifier::BOLD);
    }

    Line::from(vec![
        Span::styled(pad(&format!(" {}", name_of(path)), NAME_W), theme::text()),
        Span::styled(shown, theme::muted()),
        Span::raw(" ".repeat(gap)),
        Span::styled(format!("{:<6}", level.name()), style),
        Span::styled(format!("  {from} "), theme::muted()),
    ])
}

/// TEXT cut or padded to WIDTH columns.
fn pad(text: &str, width: usize) -> String {
    let mut out = String::new();

    for character in text.chars() {
        if out.width() + 1 >= width {
            break;
        }

        out.push(character);
    }

    let fill = width.saturating_sub(out.width());

    format!("{out}{}", " ".repeat(fill))
}

/// `other spaces  hidden · work: 1 folder`: what a thread of a space keeps out of its sandbox.
fn other_spaces_line(panel: &Panel) -> Option<Line<'static>> {
    let (hidden, folders) = panel.other_spaces.as_ref()?;

    let (state, style) = if *hidden {
        ("hidden", Style::default().fg(theme::pal().green))
    } else {
        ("visible · sandbox off", Style::default().fg(theme::pal().yellow))
    };

    Some(Line::from(vec![
        Span::styled(pad(" other spaces", NAME_W), theme::muted()),
        Span::styled(state, style),
        Span::styled(format!(" · {folders}"), theme::muted()),
    ]))
}
