//! The open part of a section: rows behind the margin of its box, the parts in it that open.

use ratatui::style::Style;
use ratatui::text::{Line, Span};

use super::super::{Call, Drawn, Hit};
use super::Site;
use super::row::{VERB, counted, thousands};
use crate::ui::markdown::{self, Row};
use crate::ui::padding::spaces;
use crate::ui::text_wrap::cut_spans;
use crate::ui::theme;

/// Lines of an output an open part shows: more is for an editor.
const MOST: usize = 2_000;
/// Blank lines at the end of an output parsed beyond the shown ones.
const SLACK: usize = 50;

pub(super) struct Body<'site, 'fold> {
    pub site: &'site Site<'fold>,
    pub key: usize,
    pub rows: Vec<Row>,
    /// (row of the body, what a click on it opens).
    pub hits: Vec<(usize, Hit)>,
}

impl<'site, 'fold> Body<'site, 'fold> {
    pub(super) fn new(site: &'site Site<'fold>, key: usize) -> Self {
        Self {
            site,
            key,
            rows: Vec::new(),
            hits: Vec::new(),
        }
    }

    /// Columns of a row behind the body's indent.
    pub(super) fn room(&self) -> usize {
        self.site.width.saturating_sub(self.site.margin_width() + 2)
    }

    /// The margin and INDENT columns behind it.
    pub(super) fn prefix(&self, indent: usize) -> Vec<Span<'static>> {
        let mut prefix = self.site.margin.clone();

        prefix.push(Span::raw(spaces(indent)));

        prefix
    }

    pub(super) fn gap(&mut self) {
        self.rows.push(Row::plain(Line::from(self.site.margin.clone())));
    }

    pub(super) fn line(&mut self, spans: Vec<Span<'static>>) {
        let mut row = self.prefix(2);

        row.extend(cut_spans(spans, self.room()));
        self.rows.push(Row::plain(Line::from(row)));
    }

    pub(super) fn label(&mut self, text: impl Into<String>) {
        self.line(vec![Span::styled(text.into(), theme::muted())]);
    }

    /// LEFT, and RIGHT at the right edge.
    pub(super) fn split(&mut self, left: Vec<Span<'static>>, right: &str) {
        let right_width = Span::raw(right).width();
        let left = cut_spans(left, self.room().saturating_sub(right_width + 2));
        let used: usize = left.iter().map(Span::width).sum();
        let mut spans = left;

        spans.push(Span::raw(spaces(self.room().saturating_sub(used + right_width))));
        spans.push(Span::styled(right.to_string(), theme::muted()));
        self.line(spans);
    }

    /// LABEL in the verb's column, then SPANS at the object's.
    pub(super) fn field(&mut self, label: &str, spans: Vec<Span<'static>>) {
        let fill = VERB.saturating_sub(Span::raw(label).width()).max(1);
        let mut row = vec![Span::styled(label.to_string(), theme::muted()), Span::raw(spaces(fill))];

        row.extend(spans);
        self.line(row);
    }

    /// TEXT at the object's column, wrapped; each line keeps its indent.
    pub(super) fn deep(&mut self, text: &str, style: Style) {
        for line in text.replace('\t', "    ").split('\n') {
            let words = line.trim_start_matches(' ');
            let indent = (line.len() - words.len()).min(self.room() / 2);
            let prefix = self.prefix(2 + VERB + indent);

            self.rows
                .extend(markdown::plain(words, self.site.width, style, &prefix));
        }
    }

    pub(super) fn markdown(&mut self, text: &str) {
        let prefix = self.prefix(2);

        self.rows
            .extend(super::super::memo::markdown(text, self.site.width, &prefix));
    }

    /// Part PART starts open or not (OPEN), unless the owner turned it.
    pub(super) fn is_open(&self, part: usize, open: bool) -> bool {
        self.site.fold.part(self.key, part, open)
    }

    /// The head of part PART: LEFT and RIGHT, a click opens or closes it. SHOWN: it is open.
    pub(super) fn head(&mut self, part: usize, shown: bool, left: Vec<Span<'static>>, right: &str) {
        let mark = Span::styled(if shown { "▾ " } else { "▸ " }, theme::muted());

        self.hits.push((self.rows.len(), Hit::Part { run: self.key, part }));
        self.split([vec![mark], left].concat(), right);
    }

    /// The line that opens the REST behind part PART, closes it again when it is OPEN.
    pub(super) fn more(&mut self, part: usize, open: bool, rest: &str) {
        let label = if open { "show less" } else { rest };

        self.head(part, open, vec![Span::styled(label.to_string(), theme::muted())], "");
    }

    /// Link the last row's columns FROM to TO (behind the body's indent) to URL.
    pub(super) fn link(&mut self, from: usize, to: usize, url: String) {
        let start = self.site.margin_width() + 2;
        let edge = self.site.width;
        let column = |at: usize| u16::try_from((start + at).min(edge)).unwrap_or(u16::MAX);

        if let Some(row) = self.rows.last_mut() {
            row.links.push((column(from), column(to), url));
        }
    }

    /// Link every row from ROW on that says LABEL to the place PATH:LINE.
    pub(super) fn link_place(&mut self, label: &str, path: &str, line: usize) {
        let spans = self.rows.last().map_or(&[][..], |row| &row.line.spans);
        let text: String = spans.iter().map(|span| span.content.as_ref()).collect();
        let Some(at) = text.find(label) else { return };
        let from = Span::raw(&text[..at])
            .width()
            .saturating_sub(self.site.margin_width() + 2);

        self.link(from, from + Span::raw(label).width(), place_url(path, line));
    }

    /// The last LIMIT lines of CALL's output; part PART opens its last `MOST`, a longer one links its kept file.
    pub(super) fn output(&mut self, part: usize, call: &Call, limit: usize) {
        let raw = call.whole(&self.site.thread.id);
        let formatted = super::json::pretty(&raw);
        let output: &str = formatted.as_deref().unwrap_or(&raw);
        let open = self.is_open(part, false);
        let most = if open { MOST } else { limit };

        // only the shown lines get parsed: an output can hold a million
        let from = output
            .rmatch_indices('\n')
            .nth(most + SLACK)
            .map_or(0, |(at, _)| at + 1);
        let lines = crate::ui::ansi::to_lines(&output[from..]);
        let count = output[..from].matches('\n').count() + lines.len();
        if count == 0 {
            return;
        }

        let shown = count.min(most).min(lines.len());

        let range = if shown < count {
            format!("last {} of {}", thousands(shown), counted(count, "line"))
        } else {
            counted(count, "line")
        };

        let label = vec![
            Span::styled("output  ", theme::muted()),
            Span::styled(range, theme::muted()),
        ];

        if count > limit {
            self.head(part, open, label, "");
        } else {
            self.line(label);
        }

        if open && count > MOST {
            self.kept(call);
        }

        let style = theme::text();

        for line in &lines[lines.len() - shown..] {
            let text: String = line.spans.iter().map(|span| span.content.as_ref()).collect();

            self.deep(&text, style);
        }
    }

    /// Links the kept file of CALL's whole output, if on disk; the path is not shown, it would be 90 columns.
    fn kept(&mut self, call: &Call) {
        let kept = call.kept(&self.site.thread.id);
        if !kept.exists() {
            return;
        }

        let words = "all of it";

        self.line(vec![Span::styled(words, theme::text())]);
        self.link(0, Span::raw(words).width(), format!("file://{}", kept.display()));
    }

    /// TEXT at the object's column, its lines after LIMIT behind part PART.
    pub(super) fn long(&mut self, part: usize, text: &str, limit: usize) {
        let formatted = super::json::pretty(text);
        let text = formatted.as_deref().unwrap_or(text);
        let count = text.lines().count();

        // a rest of 2 lines would cost 1 for its own line
        let long = count > limit + 2;
        let open = self.is_open(part, false);
        let shown = if long && !open { limit } else { count };

        for line in text.lines().take(shown) {
            self.deep(line, theme::text());
        }

        if long {
            self.more(part, open, &format!("{} more lines", thousands(count - limit)));
        }
    }

    /// 0 empty rows at its end, 1 to the row below it.
    pub(super) fn trim(&mut self) {
        let empty =
            |row: &Row| row.line.width() <= self.site.margin_width() + 2 && is_blank(row, self.site.margin.len());

        while self.rows.last().is_some_and(empty) {
            self.rows.pop();
        }

        if !self.rows.is_empty() {
            self.gap();
        }
    }

    pub(super) fn finish(self, drawn: &mut Drawn) {
        let at = drawn.rows.len();

        drawn.rows.extend(self.rows);
        drawn
            .hits
            .extend(self.hits.into_iter().map(|(row, hit)| (at + row, hit)));
        drawn.body(at, Hit::Run(self.key));
    }
}

/// 0 letters in ROW behind its MARGIN spans.
fn is_blank(row: &Row, margin: usize) -> bool {
    row.line
        .spans
        .iter()
        .skip(margin)
        .all(|span| span.content.trim().is_empty())
}

/// The link of line LINE (0: the file) of PATH, relative to the folder of the thread.
pub(super) fn place_url(path: &str, line: usize) -> String {
    if line == 0 {
        format!("file://{path}")
    } else {
        format!("file://{path}#L{line}")
    }
}
