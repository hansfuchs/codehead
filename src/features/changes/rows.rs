use super::{
    Body, Cat, FileDiff, HashMap, Kind, Painted, Row, Status, View, body_text, finding_lines, gh_lines, paint,
};

impl View {
    pub(super) fn build(&mut self, width: u16) {
        let side = self.side_by_side(width);
        if self.layout.built == Some((width, side)) {
            return;
        }

        self.layout.built_w = width;
        self.classifier.fresh_rank = self
            .classifier
            .rank
            .as_ref()
            .is_some_and(|rank| rank.key == crate::domain::changes::rank::key(&self.changes.files));

        // reviewed / all per level
        let levels = self.levels();
        let mut counts = [(0, 0); 4];

        for (file, level) in self.changes.files.iter().zip(&levels) {
            counts[*level as usize].1 += 1;
            counts[*level as usize].0 += usize::from(self.is_reviewed(file));
        }

        self.classifier.counts = counts;

        // the shown files: the filter's hits (by relevance), else all by level (the panel's order)
        let shown: Vec<usize> = if self.filter_state.filter.trim().is_empty() {
            self.filter_state.hits.clear();
            let mut order: Vec<usize> = (0..self.changes.files.len()).collect();

            order.sort_by_key(|&i| levels[i] as usize);
            order
        } else {
            let hits = crate::ui::fuzzy::rank(
                &self.changes.files,
                &self.filter_state.filter,
                |file| file.path.clone(),
                body_text,
            );

            self.filter_state.hits = hits.iter().cloned().collect();
            hits.into_iter().map(|(index, _)| index).collect()
        };

        self.classifier.lv = levels;
        build_file_rows(side, &shown, self);
        self.layout.built = Some((width, side));

        // the cursor back on its file: the same row of it (a new diff: up to its last row)
        if let Some((path, off)) = self.pending_cursor.take()
            && let Some(i) = self.changes.files.iter().position(|file| file.path == path)
            && let Some(row) = self.layout.rows.iter().position(|row| row.head && row.file == i)
        {
            let count = self.layout.rows[row..].iter().take_while(|next| next.file == i).count();

            self.at = row + off.min(count.saturating_sub(1));
        }

        self.at = self.at.min(self.layout.rows.len().saturating_sub(1));

        // a group head under the cursor: the 1st box
        if !self
            .layout
            .rows
            .get(self.at)
            .is_some_and(|row| row.head || row.at.is_some())
            && let Some(head) = self.layout.rows.iter().position(|row| row.head)
        {
            self.at = head;
        }
    }

    /// The painted lines of HUNK of FILE (made once per diff of the file).
    pub(super) fn painted(&self, file: &FileDiff, hunk: usize) -> std::rc::Rc<Vec<Painted>> {
        let key = (file.hash, hunk);
        if let Some(painted) = self.layout.paints.borrow().get(&key) {
            return painted.clone();
        }

        let painted = std::rc::Rc::new(file.hunks.get(hunk).map_or_default(|diff_hunk| paint(file, diff_hunk)));

        self.layout.paints.borrow_mut().insert(key, painted.clone());
        painted
    }
}

fn build_file_rows(side: bool, shown: &[usize], view: &mut View) {
    let mut rows: Vec<Row> = Vec::new();

    if view.changes.stopped.is_some() {
        rows.push(Row::new(Body::Conflict, 0, None));
    }

    if !view.filter_state.filter.trim().is_empty() {
        rows.push(Row::new(Body::Hits(shown.len()), 0, None));
    }

    // group heads: the model's groups, else the path-rule categories; 0 heads for filter hits (relevance order)
    let mut last: Option<(Option<usize>, Cat)> = None;
    let mut num_w = HashMap::new();

    for &i in shown {
        let file = &view.changes.files[i];

        append_group_rows(view, &mut rows, &mut last, i, file);

        if !view.folded(file) {
            num_w.insert(
                i,
                file.hunks
                    .iter()
                    .flat_map(|hunk| &hunk.lines)
                    .filter_map(|line| line.new.max(line.old))
                    .max()
                    .unwrap_or(1)
                    .to_string()
                    .len()
                    .max(3),
            );
        }

        file_rows(&mut rows, i, file, side, view);
    }

    view.layout.num_w = num_w;
    view.layout.rows = rows;
}

fn append_group_rows(
    view: &View,
    rows: &mut Vec<Row>,
    last: &mut Option<(Option<usize>, Cat)>,
    i: usize,
    file: &FileDiff,
) {
    if view.filter_state.filter.trim().is_empty() {
        let group = view.ranked(&file.path).map(|(index, _, _)| index);

        let new_group = match (*last, group) {
            (None, _) => true,
            (Some((last_group, _)), Some(index)) => last_group != Some(index),
            (Some((last_group, last_cat)), None) => last_group.is_some() || last_cat != file.cat,
        };

        if new_group {
            rows.push(Row::new(Body::Blank, i, None));
            rows.push(Row::new(Body::Group(group, file.cat), i, None));
        }

        *last = Some((group, file.cat));
    }
}

/// The rows of file I (FILE): its head, then, unfolded, the why, the hunks with their notes, the foot.
fn file_rows(rows: &mut Vec<Row>, i: usize, file: &FileDiff, side: bool, view: &View) {
    let first = file.first_line();

    rows.push(Row::new(Body::Head, i, Some(first)));

    if view.folded(file) {
        return;
    }

    if view.ranked(&file.path).is_some_and(|(_, _, why)| !why.is_empty()) {
        rows.push(Row::new(Body::Why, i, Some(first)));
    }

    if file.binary || file.hunks.is_empty() {
        rows.push(Row::new(Body::Note(file_note(file)), i, Some(first)));
    }

    // a new or deleted file: 1 side only, unified uses the room
    let side = side && !matches!(file.status, Status::New | Status::Deleted);

    for (hunk_index, hunk) in file.hunks.iter().enumerate() {
        rows.push(Row::new(Body::Hunk(hunk_index), i, Some(hunk.new.max(1))));
        let lines = &hunk.lines;

        if !side {
            rows.extend(
                lines
                    .iter()
                    .enumerate()
                    .map(|(index, line)| Row::new(Body::Diff(hunk_index, index), i, line.new.or(line.old))),
            );
            continue;
        }

        // side by side: a run of removed lines pairs with the added lines after it

        side_rows(rows, i, hunk_index, lines, 0);
    }

    // findings, then review comments: under the 1st diff row of their line, else at the box's end
    append_file_notes(rows, i, file, view);

    rows.push(Row::new(Body::Blank, i, None));
}

fn side_rows(rows: &mut Vec<Row>, i: usize, hunk_index: usize, lines: &[super::DLine], mut offset: usize) {
    while offset < lines.len() {
        if lines[offset].kind == Kind::Ctx {
            rows.push(Row::new(
                Body::Side(hunk_index, Some(offset), Some(offset)),
                i,
                lines[offset].new,
            ));
            offset += 1;
            continue;
        }

        let (removed, added) = crate::ui::diff_paint::change_run(lines, offset);

        for j in 0..removed.max(added) {
            let (old_index, new_index) = (
                (j < removed).then_some(offset + j),
                (j < added).then_some(offset + removed + j),
            );
            let at = new_index
                .and_then(|index| lines[index].new)
                .or_else(|| (added > 0).then(|| lines[offset + removed].new).flatten())
                .or_else(|| old_index.and_then(|index| lines[index].old));

            rows.push(Row::new(Body::Side(hunk_index, old_index, new_index), i, at));
        }

        offset += removed + added;
    }
}

fn append_file_notes(rows: &mut Vec<Row>, i: usize, file: &FileDiff, view: &View) {
    let start = rows.iter().rposition(|row| row.head && row.file == i).unwrap_or(0);
    let mut notes: Vec<(u32, Vec<Row>)> = Vec::new();

    collect_file_notes(i, file, &mut notes, view);

    let added = |row: &Row| row.comment.is_some() || row.finding.is_some() || matches!(row.body, Body::Gh(..));

    for (line, note_rows) in notes {
        // the last row of the 1st run on that line, 0 why / note row (they carry the 1st changed line too)
        let hit = |row: &Row| {
            !row.head
                && !row.hunk
                && !matches!(row.body, Body::Why | Body::Note(_))
                && !added(row)
                && row.at == Some(line)
        };

        // a removed line counts by its old number: the line LINE of the new text comes first
        let new_side = |row: &Row| match row.body {
            Body::Diff(hunk, index) => file.hunks[hunk].lines[index].new.is_some(),
            Body::Side(_, _, added) => added.is_some(),
            _ => true,
        };
        let found = rows[start..]
            .iter()
            .position(|row| hit(row) && new_side(row))
            .or_else(|| rows[start..].iter().position(hit));

        let at = found.map_or(rows.len(), |offset| {
            let first = start + offset;

            first + 1 + rows[first + 1..].iter().take_while(|row| hit(row)).count()
        });

        // after the notes already under that row
        let at = at + rows[at..].iter().take_while(|row| added(row)).count();

        rows.splice(at..at, note_rows);
    }
}

fn collect_file_notes(i: usize, file: &FileDiff, notes: &mut Vec<(u32, Vec<Row>)>, view: &View) {
    for (fi, finding) in view
        .reviewer
        .review
        .iter()
        .flat_map(|review| review.findings.iter().enumerate())
        .filter(|(_, finding)| finding.file == file.path)
    {
        let count = finding_lines(finding, view.note_width()).len();

        notes.push((
            finding.line,
            (0..count)
                .map(|row| Row::new(Body::Finding(fi, row), i, Some(finding.line)))
                .collect(),
        ));
    }

    // open comments only (resolved: the panel's RESOLVED); C folded: 1 row each
    let here: Vec<usize> = view
        .comment_state
        .comments
        .iter()
        .enumerate()
        .filter(|(ci, comment)| comment.open() && view.comment_path(*ci).is_some_and(|path| path == file.path))
        .map(|(ci, _)| ci)
        .collect();

    for (ci, comment) in here.into_iter().map(|ci| (ci, &view.comment_state.comments[ci])) {
        let count = view.clines(comment).len();

        notes.push((
            comment.line,
            (0..count)
                .map(|line| Row::new(Body::Comment(ci, line), i, Some(comment.line)))
                .collect(),
        ));
    }

    // PR mode: the GitHub threads on the file's lines
    for (ti, thread) in view
        .pr_src
        .iter()
        .flat_map(|src| src.threads.iter().enumerate())
        .filter(|(_, thread)| thread.path.as_deref() == Some(file.path.as_str()))
    {
        let count = gh_lines(thread, view.note_width()).len();
        let line = thread.line.unwrap_or(0);

        notes.push((
            line,
            (0..count)
                .map(|row| Row::new(Body::Gh(ti, row), i, Some(line)))
                .collect(),
        ));
    }
}

fn file_note(file: &FileDiff) -> &'static str {
    if file.binary {
        "binary file"
    } else {
        "0 line changes (mode or rename)"
    }
}
