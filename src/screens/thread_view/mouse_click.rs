use super::{Duration, HashSet, Hit, Instant, Pane, Position, View, chat, drawn_cols, open_url, word_at};
impl View {
    pub(super) fn mouse_row(&mut self, at: Position) {
        let Some(row) = self.row_at(at.y) else {
            self.selection.sel = None;
            return;
        };

        let col = at.x - self.layout.stream_rect.x;
        if mouse_link(self, row, col) || mouse_copy(self, row, col) || mouse_hit(self, row, col) {
            return;
        }

        mouse_select(self, row, col);
    }

    /// Open URL: a file at its line in the editor, a whole file in the files view, a commit in the
    /// changes view, a page in the browser.
    pub(super) fn follow_link(&mut self, url: &str) {
        if let Some(file) = url.strip_prefix("file://") {
            self.follow_file(file);
        } else if let Some(hash) = url.strip_prefix(chat::COMMIT) {
            self.go_to(Pane::Changes);
            self.panes.changes.show_commit(hash);
        // an agent's link: web and mail only (a custom scheme runs a handler program)
        } else if open_url(url) {
            self.toast(format!("open {url}"));
        } else {
            self.toast(format!("not opened (only http, https, mailto): {url}"));
        }
    }

    /// FILE: `path` or `path#L12`, a relative path is in the thread's folder.
    fn follow_file(&mut self, file: &str) {
        let line = file
            .rsplit_once("#L")
            .and_then(|(path, line)| Some((path, line.parse().ok()?)));

        if let Some((path, line)) = line {
            self.open_at(path, line);
            return;
        }

        let path = self.cwd.join(file);

        self.panes.files.show(&path);
        self.set_pane(Pane::Files);
    }

    pub(super) fn toggle_hit(&mut self, hit: Hit) {
        match hit {
            Hit::Thought(key) => toggle_fold(&mut self.stream.open_thoughts, key),
            Hit::Run(key) if self.thread.fold_auto(key) => {}
            Hit::Run(key) => toggle_fold(&mut self.stream.open, key),
            Hit::Part { run, part } => toggle_fold(&mut self.stream.parts, (run, part)),
            Hit::PickUp(i) => {
                self.pick_up(i);
                return;
            }
            Hit::Choice(i) => {
                mouse_choice(self, i);
                return;
            }
        }

        self.section_toggled(hit);
    }
}
fn toggle_fold<Key: Eq + std::hash::Hash + Copy>(folds: &mut HashSet<Key>, key: Key) {
    if !folds.remove(&key) {
        folds.insert(key);
    }
}

fn mouse_link(view: &mut View, row: usize, col: u16) -> bool {
    let link = view.stream.drawn.rows[row]
        .links
        .iter()
        .find(|(start, end, _)| col >= *start && col < *end)
        .map(|(_, _, url)| url.clone());
    let Some(url) = link else { return false };

    view.follow_link(&url);
    true
}

fn mouse_copy(view: &mut View, row: usize, col: u16) -> bool {
    let drawn_row = &view.stream.drawn.rows[row];

    if let Some(text) = drawn_row
        .copies
        .iter()
        .find(|(start, end, _)| col >= *start && col < *end)
        .map(|(_, _, text)| text.clone())
    {
        view.copy(&text);
        return true;
    }

    false
}

/// A click on the text or the box of a target; right of it on the same line is not on it.
fn mouse_hit(view: &mut View, row: usize, col: u16) -> bool {
    if !drawn_cols(&view.stream.drawn.rows[row].line).contains(&col) {
        return false;
    }

    let Some(hit) = view.stream.drawn.hits.get(&row).copied() else {
        return false;
    };

    view.toggle_hit(hit);
    true
}

fn mouse_choice(view: &mut View, i: usize) {
    if let Some(ask) = view.thread.asks.first().cloned()
        && !view.ask.sent
    {
        let act = view.ask.click(&ask, i);

        view.ask_act(act);
    }
}

fn mouse_select(view: &mut View, row: usize, col: u16) {
    let count = match view.selection.clicks {
        Some((at, cell, clicks)) if at.elapsed() < Duration::from_millis(400) && cell == (row, col) => clicks % 3 + 1,
        _ => 1,
    };

    view.selection.clicks = Some((Instant::now(), (row, col), count));
    let text: String = view.stream.drawn.rows[row]
        .line
        .spans
        .iter()
        .map(|span| span.content.as_ref())
        .collect();

    // selection: 1 click starts it, 2 select the word, 3 the row
    view.selection.sel = match count {
        2 => {
            let (start, end) = word_at(&text, col);

            Some(((row, start), (row, end)))
        }
        3 => Some(((row, 0), (row, text.chars().count().saturating_sub(1) as u16))),
        _ => None,
    };

    if let Some(selected) = view.selection.sel.and_then(|_| view.selected()) {
        view.copy(&selected);
    }

    view.selection.dragging = count == 1;
    view.selection.drag_from = Some((row, col));
}
