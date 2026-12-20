//! The form beside the editor: a column at its right, a sheet under it on a narrow screen.

use super::{App, Field, Frame, Line, Modifier, Paragraph, Rect, Span, Style, agents, theme};
use crate::features::code::Place;
use crate::ui::keys::SEND_KEY;
use ratatui::layout::{Constraint, Layout, Margin};
use ratatui::widgets::Clear;
use std::path::Path;
use unicode_width::UnicodeWidthStr;

/// The column on a wide screen, on a narrower one, the screen it needs.
const WIDE: (u16, u16) = (46, 120);
const NARROW: (u16, u16) = (38, 100);
const SHEET_ROWS: u16 = 17;
/// The prompt's text rows in the column: it grows from the 1st to the 2nd, then scrolls.
const PROMPT_ROWS: (u16, u16) = (5, 8);

/// AREA as the editor's part and the form's.
pub(super) fn split(area: Rect) -> (Rect, Rect) {
    let column = [WIDE, NARROW]
        .into_iter()
        .find(|(_, screen)| area.width + 2 >= *screen)
        .map(|(width, _)| width);

    let (editor_width, editor_height) = match column {
        Some(width) => (area.width - width, area.height),
        None => (area.width, area.height - SHEET_ROWS.min(area.height / 2)),
    };

    let editor = Rect {
        width: editor_width,
        height: editor_height,
        ..area
    };

    let form = if column.is_some() {
        Rect {
            x: editor.right(),
            width: area.width - editor_width,
            ..area
        }
    } else {
        Rect {
            y: editor.bottom(),
            height: area.height - editor_height,
            ..area
        }
    };

    (editor, form)
}

/// The rows of the form still free, top to bottom.
struct Rows {
    left: Rect,
    /// A column: labels and empty rows between its fields.
    roomy: bool,
}

impl Rows {
    fn take(&mut self, height: u16) -> Rect {
        let height = height.min(self.left.height);
        let taken = Rect { height, ..self.left };

        self.left.y += height;
        self.left.height -= height;

        taken
    }

    fn gap(&mut self) {
        if self.roomy {
            self.take(1);
        }
    }

    fn label(&mut self, frame: &mut Frame, text: &str, focused: bool) {
        if !self.roomy {
            return;
        }

        let style = if focused { theme::accent_bold() } else { theme::muted() };
        let row = self.take(1);

        frame.render_widget(Paragraph::new(Span::styled(text.to_string(), style)), row);
    }
}

impl App {
    /// The form in AREA, its agents list over the editor (EDITOR).
    pub(super) fn draw_code_form(&mut self, frame: &mut Frame, area: Rect, editor: Rect) {
        let whole = area.union(editor);

        if self.task_space.form.is_some() {
            frame.render_widget(Clear, whole);
        }

        if self.draw_space_form(frame, whole) {
            return;
        }

        let roomy = area.width < editor.width || area.height >= SHEET_ROWS * 2;
        let inner = area.inner(Margin::new(2, u16::from(roomy)));
        let mut rows = Rows { left: inner, roomy };

        frame.render_widget(Clear, area);
        self.code_form.regions.form = area;
        self.code_form.regions.list = list_area(area, editor);

        pair(frame, rows.take(1), "New thread", "esc: back to your file");
        rows.gap();
        self.draw_form_prompt(frame, &mut rows);
        rows.gap();
        self.draw_form_agents(frame, &mut rows);
        rows.gap();

        self.draw_form_space(frame, &mut rows);
        self.draw_form_branch(frame, &mut rows);
        rows.gap();
        self.draw_form_start(frame, rows.left);
        theme::fill(frame.buffer_mut(), area, theme::section());

        if self.unsaved_question() {
            let height = super::code_unsaved::ROWS.min(area.height);
            let bottom = Rect {
                y: area.bottom() - height,
                height,
                ..area
            };

            self.draw_unsaved(frame, bottom);
        }

        self.draw_form_agents_list(frame);
        self.draw_where_menu(frame, frame.area());
    }

    fn draw_form_prompt(&mut self, frame: &mut Frame, rows: &mut Rows) {
        let focused = self.compose.field == Field::Prompt && self.form_keys();
        let width = rows.left.width.saturating_sub(2);
        let typed = self.compose.prompt.rows_for(width) as u16;

        rows.label(frame, "Prompt", focused);

        // the agents, the space, the branch and the start keep their rows
        let below = self.space_rows(rows.roomy) + if rows.roomy { 8 } else { 4 };
        let free = rows.left.height.saturating_sub(below).max(2);

        let height = if rows.roomy {
            (typed.clamp(PROMPT_ROWS.0, PROMPT_ROWS.1) + 2).min(free)
        } else {
            free
        };

        let field = rows.take(height);
        let style = Style::default().bg(theme::pal().surface0).fg(theme::pal().text);

        frame.render_widget(Paragraph::new("").style(style), field);
        self.code_form.regions.prompt = field;

        let inner = self.draw_place(frame, field.inner(Margin::new(1, 0)));

        self.compose.prompt.marks = self.agent_names();
        self.compose.prompt.style = Some(style);
        self.compose.prompt.render(frame, inner, focused);
    }

    /// The place in the code at the bottom of the prompt's field AREA; the rest of it.
    pub(super) fn draw_place(&self, frame: &mut Frame, area: Rect) -> Rect {
        let Some(place) = self.code_form.place.as_ref().filter(|_| area.height > 1) else {
            return area;
        };

        let row = Rect {
            y: area.bottom() - 1,
            height: 1,
            ..area
        };
        let (name, what) = place_texts(place);

        pair_styled(frame, row, Span::styled(name, theme::fg(theme::pal().sky)), &what);

        Rect {
            height: area.height - 1,
            ..area
        }
    }

    /// The picked agents, 1 row of plan usage per login under them.
    fn draw_form_agents(&mut self, frame: &mut Frame, rows: &mut Rows) {
        let focused = self.compose.field == Field::Agents && self.form_keys();

        rows.label(frame, "Agents", focused);

        let field = rows.take(1);
        let picked: Vec<&agents::Agent> = self
            .compose
            .picks
            .iter()
            .filter_map(|pick| self.agent_list.agents.iter().find(|agent| agent.name == *pick))
            .collect();

        let mut names = Vec::new();

        for agent in &picked {
            let color = agents::color(agent.color.as_deref());

            names.push(Span::styled(
                format!("{} ", agent.name),
                theme::fg(color).add_modifier(Modifier::BOLD),
            ));
        }

        match picked.as_slice() {
            [] => names.push(Span::styled("0 agents picked", theme::muted())),
            [agent] => names.push(Span::styled(crate::ui::cards::tech(agent), theme::muted())),
            _ => {}
        }

        field_row(frame, field, names, "enter: pick", focused);

        let plans = &self.agent_list.plans;
        let mut logins: Vec<String> = picked
            .iter()
            .map(|agent| agent.login())
            .filter(|login| plans.iter().any(|window| window.harness == *login))
            .collect();

        logins.sort();
        logins.dedup();

        // a sheet: the branch and the start keep their rows
        let room = rows
            .left
            .height
            .saturating_sub(self.space_rows(rows.roomy) + if rows.roomy { 7 } else { 2 });

        for login in logins.iter().take(usize::from(room)) {
            draw_usage(frame, rows.take(1), login, plans);
        }

        self.code_form.regions.agents = field;
    }

    /// A repo in 0 space: 0 thread starts before it has one.
    fn draw_form_space(&mut self, frame: &mut Frame, rows: &mut Rows) {
        self.code_form.regions.space = Rect::default();

        if !self.space_row_shown() {
            return;
        }

        let focused = self.compose.field == Field::Space && self.form_keys();

        rows.label(frame, "Space", focused);

        let field = rows.take(2);

        self.draw_space_row(frame, field, if rows.roomy { "" } else { " space  " });
        self.code_form.regions.space = field;
        rows.gap();
    }

    fn space_rows(&self, roomy: bool) -> u16 {
        match (self.space_row_shown(), roomy) {
            (false, _) => 0,
            (true, false) => 2,
            (true, true) => 4,
        }
    }

    fn draw_form_branch(&mut self, frame: &mut Frame, rows: &mut Rows) {
        let focused = self.compose.field == Field::Where && self.form_keys();

        rows.label(frame, "Branch", focused);

        let field = rows.take(1);
        let choices = !self.repository.wheres.is_empty() && self.cfg.repo.is_some();
        let hint = if choices { "enter: change" } else { "" };

        field_row(
            frame,
            field,
            vec![Span::raw(self.where_chip().replace(" · ", " "))],
            hint,
            focused,
        );

        // a choice that does more than work here says so
        if rows.roomy && self.repository.where_i != 0 {
            let note = theme::fit_hints(&self.where_text(), field.width).to_string();

            frame.render_widget(Paragraph::new(Span::styled(note, theme::muted())), rows.take(1));
        }

        self.code_form.regions.branch = if choices { field } else { Rect::default() };
        self.preview.regions.where_chip = field;
    }

    /// The start at the bottom of AREA; above it: where the rest is, a missing login.
    fn draw_form_start(&mut self, frame: &mut Frame, area: Rect) {
        let keys = format!(" {SEND_KEY} ");
        let width = (keys.width() + 6) as u16;
        let start = Line::from(vec![
            Span::styled(keys, theme::pill().add_modifier(Modifier::BOLD)),
            Span::styled(" start", theme::bold()),
        ]);

        let [above, bottom] = Layout::vertical([Constraint::Min(0), Constraint::Length(1)]).areas(area);

        pair_line(frame, bottom, start, "alt+2: everything else");
        self.code_form.regions.start = Rect { width, ..bottom };

        let Some(warning) = self.login_warning() else { return };
        let note = Paragraph::new(warning.trim().to_string())
            .style(theme::fg(theme::pal().yellow))
            .wrap(ratatui::widgets::Wrap { trim: true });

        frame.render_widget(note, above);
    }

    fn draw_form_agents_list(&mut self, frame: &mut Frame) {
        if !self.code_form.agents {
            return;
        }

        let area = self.code_form.regions.list;

        self.compose.sidebar.rect = area;
        frame.render_widget(Clear, area);
        self.draw_agents_section(frame, area, true);
        theme::fill(frame.buffer_mut(), area, theme::section());
    }
}

/// The agents list: left of the form's column; over a sheet: at the right of the editor.
fn list_area(form: Rect, editor: Rect) -> Rect {
    let width = super::task_sidebar::SIDEBAR_WIDTH.min(editor.width);

    Rect {
        x: editor.right() - width,
        width,
        ..if form.y == editor.y { form } else { editor }
    }
}

/// The plan of LOGIN: its name, its fullest window.
fn draw_usage(frame: &mut Frame, row: Rect, login: &str, plans: &[crate::engine::limits::Window]) {
    let name = format!(" {login} ");
    let room = usize::from(row.width).saturating_sub(name.width());
    let mut spans = vec![Span::styled(name, theme::muted())];

    spans.extend(crate::ui::plan_window::heading(
        plans,
        login,
        crate::engine::now_secs(),
        usize::from(row.width),
        room,
    ));
    frame.render_widget(Paragraph::new(Line::from(spans)), row);
}

/// A field of 1 row: LEFT, its key at the right; with the keys: the accent row.
fn field_row(frame: &mut Frame, row: Rect, mut left: Vec<Span<'static>>, hint: &str, focused: bool) {
    frame.render_widget(Paragraph::new("").style(theme::panel()), row);
    left.insert(0, Span::raw(" "));

    let inner = Rect {
        width: row.width.saturating_sub(1),
        ..row
    };

    pair_line(frame, inner, Line::from(left), hint);

    if focused {
        theme::cursor_row(frame.buffer_mut(), row);
    }
}

fn pair(frame: &mut Frame, row: Rect, left: &str, hint: &str) {
    pair_styled(frame, row, Span::styled(left.to_string(), theme::bold()), hint);
}

fn pair_styled(frame: &mut Frame, row: Rect, left: Span<'static>, hint: &str) {
    pair_line(frame, row, Line::from(left), hint);
}

/// LEFT, then HINT (muted) at the end of ROW if both fit.
fn pair_line(frame: &mut Frame, row: Rect, left: Line<'static>, hint: &str) {
    let free = usize::from(row.width).saturating_sub(left.width());
    let shown = if hint.width() < free { hint } else { "" };
    let width = shown.width() as u16;
    let right = Rect {
        x: row.right() - width,
        width,
        ..row
    };

    frame.render_widget(Paragraph::new(left), row);
    frame.render_widget(Paragraph::new(Span::styled(shown.to_string(), theme::muted())), right);
}

/// `landed_main.rs:85-92`, `8 lines selected`; 0 selection: the cursor's line.
fn place_texts(place: &Place) -> (String, String) {
    let name = Path::new(&place.file)
        .file_name()
        .map_or_else(|| place.file.clone(), |name| name.to_string_lossy().into_owned());

    if place.text.trim().is_empty() {
        return (format!("{name}:{}", place.first), "the cursor's line".into());
    }

    let count = place.last.saturating_sub(place.first) as usize + 1;
    let selected = format!("{} selected", crate::domain::naming::counted(count, "line"));

    if count == 1 {
        return (format!("{name}:{}", place.first), selected);
    }

    (format!("{name}:{}-{}", place.first, place.last), selected)
}
