//! The cursor on the sections of the chat: the keys move from row to row, open, follow, copy.

use super::{Hit, KeyCode, KeyEvent, KeyModifiers, Region, View, chat};
use crate::domain::outcome::Sort;
use crate::domain::outcome::page::page;
use crate::ui::padding::width;
use crate::ui::theme;

/// Where the cursor stands: stop STOP of SECTION, 0 its head.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Cursor {
    pub(super) section: Hit,
    pub(super) stop: usize,
}

impl View {
    /// The rows the cursor stops at, from the top: the heads of the sections, inside an open one
    /// its parts and its links.
    fn section_stops(&self) -> Vec<(Cursor, usize)> {
        let drawn = &self.stream.drawn;
        let mut stops = Vec::new();

        for row in 0..drawn.rows.len() {
            stops.extend(stop_at(drawn, row, stops.last()));
        }

        stops
    }

    pub(super) fn has_sections(&self) -> bool {
        self.stream
            .drawn
            .hits
            .values()
            .any(|hit| !matches!(hit, Hit::Choice(_)))
    }

    /// The cursor to the last section: the newest is what the owner asks about.
    pub(super) fn focus_sections(&mut self) {
        self.stream.cursor = self.section_stops().last().map(|(cursor, _)| *cursor);
        self.show_cursor();
    }

    /// The cursor to the section ROW is in. False: ROW is in none.
    pub(super) fn focus_section_at(&mut self, row: usize) -> bool {
        let Some(section) = section_at(&self.stream.drawn, row) else {
            return false;
        };

        let stop = self
            .section_stops()
            .into_iter()
            .rfind(|(cursor, at)| cursor.section == section && *at <= row);

        self.stream.cursor = stop.map(|(cursor, _)| cursor);
        stop.is_some()
    }

    /// The drawn row under the cursor. Its stop is gone (a part closed): the one before it.
    pub(super) fn cursor_row(&self) -> Option<usize> {
        let cursor = self.stream.cursor?;

        self.section_stops()
            .into_iter()
            .rfind(|(at, _)| at.section == cursor.section && at.stop <= cursor.stop)
            .map(|(_, row)| row)
    }

    pub(super) fn key_sections(&mut self, key: KeyEvent) -> Option<bool> {
        let held = KeyModifiers::CONTROL | KeyModifiers::ALT | KeyModifiers::SUPER;
        let shift = key.modifiers.contains(KeyModifiers::SHIFT);

        if self.region() != Region::Sections || key.modifiers.intersects(held) && key.code != KeyCode::Enter {
            return None;
        }

        match key.code {
            KeyCode::PageUp | KeyCode::PageDown => return None,
            KeyCode::Up | KeyCode::Down if shift => return None,
            KeyCode::Up => self.move_cursor(-1),
            KeyCode::Down => self.move_cursor(1),
            KeyCode::Esc => self.set_region(Region::Prompt),
            KeyCode::Enter => self.act_on_row(),
            KeyCode::Char('e') => self.open_row_file(),
            KeyCode::Char('w') => self.toggle_steps(),
            KeyCode::Char('y') => self.copy_row(),
            KeyCode::Char('n') => self.next_red(1),
            KeyCode::Char('N') => self.next_red(-1),
            _ => {}
        }

        Some(false)
    }

    fn move_cursor(&mut self, step: isize) {
        let stops = self.section_stops();

        let Some(last) = stops.len().checked_sub(1) else {
            self.set_region(Region::Prompt);
            return;
        };

        let row = self.cursor_row();
        let at = stops.iter().position(|(_, at)| Some(*at) == row).unwrap_or(last);

        self.stream.cursor = Some(stops[at.saturating_add_signed(step).min(last)].0);
        self.show_cursor();
    }

    /// Scroll only as far as the cursor's row needs: 1 row of the chat stays visible around it.
    fn show_cursor(&mut self) {
        let Some(row) = self.cursor_row() else { return };
        let height = usize::from(self.layout.stream_rect.height);
        let total = self.stream.drawn.rows.len();
        let top = total.saturating_sub(self.stream.back + height);
        let highest = (row + 2).saturating_sub(height);
        let top = top.max(highest).min(row.saturating_sub(1));

        self.stream.back = total.saturating_sub(top + height);
        self.stream.sections.hold = true;
    }

    /// Enter: open or close what is under the cursor, else follow its link.
    fn act_on_row(&mut self) {
        let Some(row) = self.cursor_row() else { return };

        if let Some(hit) = self.stream.drawn.hits.get(&row).copied() {
            self.toggle_hit(hit);
        } else if let Some(url) = link_of(&self.stream.drawn, row).map(String::from) {
            self.follow_link(&url);
        }
    }

    /// The run the cursor is in.
    fn cursor_run(&self) -> Option<&chat::Run> {
        let Hit::Run(key) = self.stream.cursor?.section else {
            return None;
        };

        self.thread.items.iter().find_map(|item| match item {
            chat::Item::Run(run) if run.key == key => Some(run),
            _ => None,
        })
    }

    /// e: the file of the row at its line, on the head the first file of the section.
    fn open_row_file(&mut self) {
        let Some(row) = self.cursor_row() else { return };
        let linked = link_of(&self.stream.drawn, row)
            .filter(|url| url.starts_with("file://"))
            .map(String::from);

        let first = || {
            let run = self.cursor_run()?;

            run.first_place(&self.id)
                .map(|(path, line)| format!("file://{path}#L{line}"))
        };

        match linked.or_else(first) {
            Some(url) => self.follow_link(&url),
            None => self.toast("0 files on this row"),
        }
    }

    /// w: what ran instead of what came out of it, and back.
    fn toggle_steps(&mut self) {
        let Some(Hit::Run(key)) = self.stream.cursor.map(|cursor| cursor.section) else {
            return;
        };

        if self.cursor_run().is_none() {
            return;
        }

        if !self.stream.steps.remove(&key) {
            self.stream.steps.insert(key);
        }

        let open =
            self.stream.all_runs || self.stream.open.contains(&key) || self.cursor_run().is_some_and(|run| run.auto);

        self.stream.cursor = Some(Cursor {
            section: Hit::Run(key),
            stop: 0,
        });

        if open {
            self.section_toggled(Hit::Run(key));
        } else {
            self.toggle_hit(Hit::Run(key));
        }
    }

    fn copy_row(&mut self) {
        let Some(row) = self.cursor_row() else { return };
        let section = self.stream.cursor.map(|cursor| cursor.section);
        let on_head = self.stream.cursor.is_some_and(|cursor| cursor.stop == 0);
        let of_run = self.cursor_run().filter(|_| on_head).and_then(run_text);
        let messages = self.thread.items.iter().filter_map(chat::Item::message);
        let of_message = messages
            .filter(|message| on_head && Some(Hit::Run(message.key)) == section)
            .map(|message| message.text.clone())
            .next();
        let of_link = || link_of(&self.stream.drawn, row).map(link_text);

        let text = of_run
            .or(of_message)
            .or_else(of_link)
            .unwrap_or_else(|| row_text(&self.stream.drawn, row));

        self.copy(&text);
    }

    /// n / N: the next / previous row that is red now.
    fn next_red(&mut self, step: isize) {
        let stops: Vec<(Cursor, usize)> = self
            .section_stops()
            .into_iter()
            .filter(|(cursor, row)| cursor.stop == 0 && is_red(&self.stream.drawn, *row))
            .collect();
        let now = self.cursor_row().unwrap_or(usize::MAX);

        let next = if step > 0 {
            stops.iter().find(|(_, row)| *row > now).or_else(|| stops.first())
        } else {
            stops.iter().rfind(|(_, row)| *row < now).or_else(|| stops.last())
        };

        match next {
            Some((cursor, _)) => {
                self.stream.cursor = Some(*cursor);
                self.show_cursor();
            }
            None => self.toast("0 red checks"),
        }
    }

    pub(super) fn section_keys(&self) -> String {
        let red = (0..self.stream.drawn.rows.len()).any(|row| is_red(&self.stream.drawn, row));
        let next = if red { " · n: next red" } else { "" };

        let steps = if self.cursor_run().is_some() {
            " · w: what ran"
        } else {
            ""
        };

        // a narrow pane cuts from the end: ctrl+. lists the rest
        format!("esc: prompt · ↑↓: move · enter: open · ctrl+.: actions{steps} · e: code tab · y: copy{next}")
    }

    /// Ctrl+. on a row: its keys as a menu.
    pub(super) fn section_context(&self) -> (String, Vec<crate::ui::context_menu::Item<super::Ctx>>) {
        use crate::ui::context_menu::Item;

        let key = |label: &str, hint: char| {
            let code = KeyCode::Char(hint);

            Item::new(
                label,
                hint.to_string(),
                super::Ctx::Key(KeyEvent::new(code, KeyModifiers::NONE)),
            )
        };

        let enter = super::Ctx::Key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
        let mut items = vec![Item::new("open / close", "enter", enter)];

        if self.cursor_run().is_some() {
            items.push(key("what ran", 'w'));
        }

        items.extend([
            key("the file in the code tab", 'e'),
            key("copy", 'y'),
            key("next red check", 'n'),
            Item::new("every row: open / close", "", super::Ctx::Menu(1)),
        ]);

        (String::from("section"), items)
    }
}

/// The section row ROW belongs to.
fn section_at(drawn: &chat::Drawn, row: usize) -> Option<Hit> {
    let on = drawn.hits.get(&row).filter(|hit| !matches!(hit, Hit::Choice(_)));

    drawn.bodies.get(&row).or(on).copied()
}

/// The stop on row ROW, the one above it is LAST: a head, a part, a link. The rows of one link
/// under each other are one stop.
fn stop_at(drawn: &chat::Drawn, row: usize, last: Option<&(Cursor, usize)>) -> Option<(Cursor, usize)> {
    let section = section_at(drawn, row)?;
    let before = last.filter(|(cursor, _)| cursor.section == section);
    let Some((cursor, above)) = before else {
        return Some((Cursor { section, stop: 0 }, row));
    };

    let link = link_of(drawn, row);
    let new_link = link.is_some() && link != link_of(drawn, *above);
    let stop = cursor.stop + 1;

    (new_link || drawn.hits.contains_key(&row)).then_some((Cursor { section, stop }, row))
}

/// The first link of ROW, not the one on its line number: every line of code has that.
fn link_of(drawn: &chat::Drawn, row: usize) -> Option<&str> {
    let row = &drawn.rows[row];

    let is_number = |from: u16, to: u16| {
        let label = columns(&row.line, usize::from(from), usize::from(to));

        label.trim().chars().all(|letter| letter.is_ascii_digit())
    };

    row.links
        .iter()
        .find(|(from, to, _)| !is_number(*from, *to))
        .map(|(_, _, url)| url.as_str())
}

/// The text of LINE in the columns FROM to TO.
fn columns(line: &super::Line<'_>, from: usize, to: usize) -> String {
    let mut at = 0;

    line.spans
        .iter()
        .flat_map(|span| span.content.chars())
        .filter(|letter| {
            let start = at;

            at += unicode_width::UnicodeWidthChar::width(*letter).unwrap_or(0);
            (from..to).contains(&start)
        })
        .collect()
}

/// URL as the owner pastes it: `src/main.rs:12`.
fn link_text(url: &str) -> String {
    url.strip_prefix("file://")
        .map_or_else(|| url.to_string(), |path| path.replace("#L", ":"))
}

/// ROW without its margin and its mark.
fn row_text(drawn: &chat::Drawn, row: usize) -> String {
    let line = &drawn.rows[row].line;

    columns(line, 0, width(line))
        .trim_matches(|letter: char| letter.is_whitespace() || "│▸▾".contains(letter))
        .to_string()
}

/// What RUN is worth on the clipboard: files, a hash, a link, the command.
fn run_text(run: &chat::Run) -> Option<String> {
    let last = run.last();
    let files: Vec<&str> = run.files().iter().map(|file| file.path.as_str()).collect();

    match run.class.sort {
        Sort::Edited => Some(files.join("\n")).filter(|text| !text.is_empty()),
        Sort::Committed => last.and_then(|call| call.head.as_ref()).map(|head| head.hash.clone()),
        Sort::Published => last.and_then(|call| page(call.logged())).map(|page| page.url),
        _ => last
            .map(|call| call.command().to_string())
            .filter(|text| !text.is_empty()),
    }
}

/// The row has the cross of a check that is red now: an old one is grey.
fn is_red(drawn: &chat::Drawn, row: usize) -> bool {
    let red = Some(theme::pal().error());

    drawn.hits.contains_key(&row)
        && drawn.rows[row]
            .line
            .spans
            .iter()
            .any(|span| span.content == "✗" && span.style.fg == red)
}
