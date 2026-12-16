//! The drafts dropdown of the task screen: repo tabs ("all", then each repo of a draft), the
//! drafts of the picked repo; enter / a click loads one, d d deletes it, the wheel scrolls.

use super::{
    App, Draft, Duration, Field, Frame, KeyCode, KeyEvent, Line, Modifier, MouseEvent, MouseEventKind, Paragraph,
    Position, Rect, Span, Style, UnicodeWidthStr, drafts, dropdown, theme, trash,
};

impl App {
    pub(super) fn drafts_key(&mut self, key: KeyEvent) {
        let Some((cur, _)) = self.draft_selection.drafts_menu else {
            return;
        };

        let count = shown_drafts(self).len();

        if self.draft_selection.drafts.is_empty() {
            self.draft_selection.drafts_menu = None;
            return;
        }

        let armed = self.draft_selection.draft_armed.take() == Some(cur);

        match key.code {
            KeyCode::Esc => self.draft_selection.drafts_menu = None,
            KeyCode::Left | KeyCode::Char('h') => step_repo(self, -1),
            KeyCode::Right | KeyCode::Char('l') => step_repo(self, 1),
            _ if count == 0 => {}
            KeyCode::Char('k') => set_drafts_cursor(self, (cur + count - 1) % count),
            KeyCode::Char('j') => set_drafts_cursor(self, (cur + 1) % count),
            _ if let Some(next) = crate::ui::list_nav::key(
                &key,
                cur,
                count,
                crate::ui::dropdown::MAX_ROWS,
                crate::ui::list_nav::Keys::All,
            ) =>
            {
                set_drafts_cursor(self, next);
            }
            KeyCode::Enter => self.load_draft(shown_drafts(self)[cur.min(count - 1)]),
            // d d: delete the draft (a 1st d asks)
            KeyCode::Char('d') | KeyCode::Delete if !armed => {
                self.draft_selection.draft_armed = Some(cur);
                self.toast("d again: delete the draft", false);
            }
            KeyCode::Char('d') | KeyCode::Delete => delete_draft(self, cur.min(count - 1)),
            _ => {}
        }
    }

    /// The open drafts dropdown: a click on a repo tab picks it, on a row loads it, next to it
    /// closes it; the wheel moves the cursor. True: the dropdown took the event.
    pub(super) fn drafts_mouse(&mut self, event: MouseEvent, at: Position) -> bool {
        let Some((cur, _)) = self.draft_selection.drafts_menu else {
            return false;
        };

        let count = shown_drafts(self).len();

        match event.kind {
            MouseEventKind::ScrollDown => set_drafts_cursor(self, (cur + 1).min(count.saturating_sub(1))),
            MouseEventKind::ScrollUp => set_drafts_cursor(self, cur.saturating_sub(1)),
            MouseEventKind::Down(ratatui::crossterm::event::MouseButton::Left) => click_drafts(self, at),
            _ => {}
        }

        true
    }

    /// The open drafts dropdown, below its field.
    pub(super) fn draw_drafts(&mut self, frame: &mut Frame, bounds: Rect) {
        let Some((cur, off)) = self.draft_selection.drafts_menu else {
            return;
        };

        let rows: Vec<(usize, String, String)> = shown_drafts(self)
            .iter()
            .map(|&i| {
                let draft = &self.draft_selection.drafts[i];

                (i, draft.name(), draft_detail(draft))
            })
            .collect();

        let count = rows.len();

        let width = rows
            .iter()
            .map(|(_, name, detail)| name.width().min(60) + detail.width() + 5)
            .max()
            .unwrap_or(0)
            .clamp(56, 96) as u16;

        // the repo tabs: 1 row above the drafts
        let Some(area) = dropdown::place(self.preview.regions.drafts, width, count.max(1) + 1, bounds, false) else {
            return;
        };

        let visible = (area.height as usize).saturating_sub(3);
        let cur = cur.min(count.saturating_sub(1));
        let off = dropdown::fit(off, cur, count, visible);

        self.draft_selection.drafts_menu = Some((cur, off));
        self.preview.regions.drafts_menu = area;
        let inner = dropdown::frame(
            frame,
            area,
            "drafts",
            "←→: repo · enter: load · d d: delete · esc: back",
            dropdown::FrameState {
                up: off > 0,
                down: off + visible < count,
                active: true,
            },
        );
        let labels = repo_labels(self);

        let repos = super::filter_draw::inset(Rect { height: 1, ..inner });

        self.draft_selection
            .drafts_repo
            .draw(frame, repos, "repo", &labels, true);
        let list = Rect {
            y: inner.y + 1,
            height: inner.height.saturating_sub(1),
            ..inner
        };

        if rows.is_empty() {
            frame.render_widget(
                Paragraph::new(Span::styled(" 0 drafts in this repo", theme::muted())),
                list,
            );
            return;
        }

        draw_draft_rows(self, frame, cur, &rows, off, list);
    }
}

/// A click: on a repo tab picks it, on a row loads it, next to the dropdown closes it.
/// The row's detail of DRAFT: repo, the agent that wrote it (if any), age.
fn draft_detail(draft: &Draft) -> String {
    let ago = crate::domain::notes::ago(std::time::UNIX_EPOCH + Duration::from_secs(draft.saved));

    if draft.author.is_empty() {
        return format!("{} · {ago}", draft.place);
    }

    format!("{} · from {} · {ago}", draft.place, draft.author)
}

fn click_drafts(app: &mut App, at: Position) {
    if app.draft_selection.drafts_repo.click(at) {
        pick_repo(app);
        return;
    }

    let row = app
        .preview
        .regions
        .draft_rows
        .iter()
        .find(|(rect, _)| rect.contains(at));

    if let Some(&(_, i)) = row {
        app.load_draft(i);
    } else if !app.preview.regions.drafts_menu.contains(at) {
        app.draft_selection.drafts_menu = None;
    }
}

/// "all", then each repo of a draft (sorted).
fn repo_labels(app: &App) -> Vec<String> {
    let mut places: Vec<String> = app
        .draft_selection
        .drafts
        .iter()
        .map(|draft| draft.place.clone())
        .filter(|place| !place.is_empty())
        .collect();

    places.sort();
    places.dedup();
    std::iter::once("all".to_string()).chain(places).collect()
}

/// The drafts of the picked repo tab: their indices in `drafts`, oldest first.
fn shown_drafts(app: &App) -> Vec<usize> {
    let labels = repo_labels(app);
    let pick = app.draft_selection.drafts_repo.i.min(labels.len() - 1);

    app.draft_selection
        .drafts
        .iter()
        .enumerate()
        .filter(|(_, draft)| pick == 0 || draft.place == labels[pick])
        .map(|(i, _)| i)
        .collect()
}

fn step_repo(app: &mut App, delta: isize) {
    let count = repo_labels(app).len();

    if app.draft_selection.drafts_repo.step(delta, count) {
        pick_repo(app);
    }
}

/// A new repo tab: its latest draft current.
fn pick_repo(app: &mut App) {
    let count = shown_drafts(app).len();

    app.draft_selection.draft_armed = None;
    app.draft_selection.drafts_menu = Some((count.saturating_sub(1), 0));
}

fn set_drafts_cursor(app: &mut App, cursor: usize) {
    if let Some(menu) = &mut app.draft_selection.drafts_menu {
        menu.0 = cursor;
    }
}

/// ROWS (draft index, name, detail) from OFF on in LIST, the row CUR highlighted.
fn draw_draft_rows(
    app: &mut App,
    frame: &mut Frame<'_>,
    cur: usize,
    rows: &[(usize, String, String)],
    off: usize,
    list: Rect,
) {
    for (nth, (i, name, detail)) in rows.iter().enumerate().skip(off).take(list.height as usize) {
        let row = Rect {
            y: list.y + (nth - off) as u16,
            height: 1,
            ..list
        };
        let highlighted = nth == cur;

        let style = if highlighted {
            theme::pill().add_modifier(Modifier::BOLD)
        } else {
            Style::default().fg(theme::pal().text)
        };

        let dim = if highlighted { theme::pill() } else { theme::muted() };
        let room = (row.width as usize).saturating_sub(detail.width() + 4);

        let name: String = if name.width() > room {
            name.chars().take(room.saturating_sub(1)).chain(['…']).collect()
        } else {
            name.clone()
        };

        let pad = room.saturating_sub(name.width());
        let line = Line::from(vec![
            Span::styled(format!(" {name}"), style),
            Span::styled(" ".repeat(pad + 2), style),
            Span::styled(format!("{detail} "), dim),
        ]);

        frame.render_widget(Paragraph::new(line).style(style), row);
        app.preview.regions.draft_rows.push((row, *i));
    }
}

/// The draft at cursor CUR of the shown list: to the trash.
fn delete_draft(app: &mut App, cur: usize) {
    let Some(&i) = shown_drafts(app).get(cur) else { return };
    let draft = app.draft_selection.drafts.remove(i);

    match trash(&drafts::path(&app.cfg.drafts, &draft.id)) {
        Ok(how) => app.toast(format!("draft {how}: {}", draft.name()), false),
        Err(error) => app.toast(format!("draft not deleted: {error}"), true),
    }

    if app.draft_selection.drafts.is_empty() {
        app.draft_selection.drafts_menu = None;
        app.compose.field = Field::Prompt;
        return;
    }

    // the repo's last draft gone: its tab goes too, "all" shows
    if shown_drafts(app).is_empty() {
        app.draft_selection.drafts_repo.i = 0;
    }

    let count = shown_drafts(app).len();

    set_drafts_cursor(app, cur.min(count.saturating_sub(1)));
}
