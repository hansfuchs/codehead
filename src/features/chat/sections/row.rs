//! The closed row every section shares: mark, verb, object, facts, verdict, time. Each has its
//! column, so that a glance down the chat reads 1 of them. Only the verdict has a color.

use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};

use crate::ui::markdown::Row;
use crate::ui::padding::spaces;
use crate::ui::text_wrap::cut_spans;
use crate::ui::theme;

/// Columns of the mark and of the verb.
const MARK: usize = 2;
pub(super) const VERB: usize = 11;
/// Columns of the right edge: 2 spaces, the verdict, the time.
const EDGE: usize = 10;
/// Columns of the time: 1 space, then `1m 16s` at most.
pub(crate) const TIME: usize = 7;
/// From this width on facts cost the object nothing.
pub(super) const WIDE: usize = 100;
/// Columns the object keeps before a fact goes.
const OBJECT: usize = 24;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Verdict {
    /// Nobody proved it.
    #[default]
    None,
    Green,
    Red,
    /// The verdict of files that changed since.
    OldGreen,
    OldRed,
    Runs,
}

impl Verdict {
    /// STALE: the files changed since.
    pub(super) fn of(good: bool, stale: bool) -> Self {
        match (good, stale) {
            (true, false) => Self::Green,
            (false, false) => Self::Red,
            (true, true) => Self::OldGreen,
            (false, true) => Self::OldRed,
        }
    }

    pub(super) fn span(self) -> Span<'static> {
        let pal = theme::pal();

        match self {
            Self::None => Span::raw(" "),
            Self::Green => Span::styled("✓", theme::fg(pal.success())),
            Self::Red => Span::styled("✗", theme::fg(pal.error()).add_modifier(Modifier::BOLD)),
            Self::OldGreen => Span::styled("✓", theme::muted()),
            Self::OldRed => Span::styled("✗", theme::muted()),
            Self::Runs => Span::styled("◦", theme::fg(pal.info())),
        }
    }
}

/// A count or a word at the right of the row.
#[derive(Clone, Debug)]
pub(super) struct Fact {
    pub text: String,
    /// It stands in for a verdict: it stays in a narrow window.
    pub keep: bool,
}

#[derive(Clone, Debug, Default)]
pub(super) struct Closed {
    pub verb: Span<'static>,
    pub object: Vec<Span<'static>>,
    pub facts: Vec<Fact>,
    pub verdict: Verdict,
    pub time: String,
    /// It left the worktree (a commit, a page): its row is a shade lighter.
    pub lit: bool,
    /// 0 mark: nothing opens under it.
    pub still: bool,
}

impl Closed {
    pub(super) fn new(verb: &'static str, object: impl Into<String>) -> Self {
        Self {
            verb: Span::styled(verb, theme::muted()),
            object: vec![Span::styled(one_line(&object.into()), theme::text())],
            ..Self::default()
        }
    }

    /// What the row quotes, behind its object.
    pub(super) fn quote(mut self, text: &str) -> Self {
        let text = one_line(text);

        if !text.is_empty() {
            self.object.push(Span::styled(format!("   {text}"), theme::muted()));
        }

        self
    }

    pub(super) fn fact(mut self, text: impl Into<String>) -> Self {
        self.facts.push(Fact {
            text: text.into(),
            keep: false,
        });

        self
    }

    /// A fact that stands in for the verdict.
    pub(super) fn stands(mut self, text: impl Into<String>) -> Self {
        self.facts.push(Fact {
            text: text.into(),
            keep: true,
        });

        self
    }

    pub(super) fn verdict(mut self, verdict: Verdict) -> Self {
        self.verdict = verdict;

        self
    }

    /// The facts that fit next to the object in ROOM of a WIDTH wide row: the last ones go first.
    fn shown_facts(&self, room: usize, width: usize) -> String {
        let object: usize = self.object.iter().map(Span::width).sum();
        let mut facts: Vec<&Fact> = self.facts.iter().filter(|fact| !fact.text.is_empty()).collect();

        loop {
            let text = facts
                .iter()
                .map(|fact| fact.text.as_str())
                .collect::<Vec<_>>()
                .join(", ")
                .replace(", +", "  +")
                .replace(", −", "  −");
            let left = room.saturating_sub(Span::raw(text.as_str()).width() + 2);
            let fits = object <= left || width >= WIDE && left >= OBJECT;
            let spare = facts.iter().rposition(|fact| !fact.keep);

            match spare.filter(|_| !fits) {
                Some(at) => facts.remove(at),
                None => return text,
            };
        }
    }

    /// The row in WIDTH columns, MARGIN of its box included.
    pub(super) fn row(&self, margin: &[Span<'static>], width: usize, open: bool) -> Row {
        let margin_width: usize = margin.iter().map(Span::width).sum();
        let room = width.saturating_sub(margin_width + MARK + VERB + EDGE);
        let facts = self.shown_facts(room, width);
        let facts_width = Span::raw(facts.as_str()).width();
        let space = if facts.is_empty() { 0 } else { facts_width + 2 };
        let object = cut_spans(self.object.clone(), room.saturating_sub(space));
        let used: usize = object.iter().map(Span::width).sum();
        let verb_fill = VERB.saturating_sub(self.verb.width());

        let mut spans = margin.to_vec();

        let mark = match (self.still, open) {
            (true, _) => "  ",
            (false, true) => "▾ ",
            (false, false) => "▸ ",
        };

        spans.push(Span::styled(mark, theme::muted()));
        spans.push(self.verb.clone());
        spans.push(Span::raw(spaces(verb_fill)));
        spans.extend(object);
        spans.push(Span::raw(spaces(room.saturating_sub(used + facts_width))));
        spans.push(Span::styled(facts, theme::muted()));
        spans.push(Span::raw("  "));
        spans.push(self.verdict.span());
        spans.push(Span::styled(format!("{:>TIME$}", self.time), theme::muted()));

        if self.lit {
            light(&mut spans[margin.len()..]);
        }

        Row::plain(Line::from(spans))
    }
}

fn light(spans: &mut [Span<'static>]) {
    for span in spans {
        span.style = span.style.patch(Style::default().bg(theme::section()));
    }
}

/// TEXT as 1 line, 1 space between its words.
pub(super) fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// MILLIS as the rows show them: `42s`, `1m 16s`, `12m`, `1h 5m`, `14h`, `5d`.
pub(crate) fn clock_text(millis: u64) -> String {
    let secs = millis / 1000;

    match secs {
        0..60 => format!("{secs}s"),
        60..600 => format!("{}m {}s", secs / 60, secs % 60),
        600..3600 => format!("{}m", secs / 60),
        3600..36_000 => format!("{}h {}m", secs / 3600, secs % 3600 / 60),
        36_000..360_000 => format!("{}h", secs / 3600),
        _ => format!("{}d", secs / 86_400),
    }
}

/// COUNT with a comma after each 3 digits: `2,058`.
pub(super) fn thousands(count: usize) -> String {
    let digits = count.to_string();
    let mut out = String::new();

    for (i, digit) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }

        out.push(digit);
    }

    out
}

/// The lines added and removed: `+214 −207`, 0 sides left out.
pub(super) fn plus_minus(add: usize, del: usize) -> String {
    match (add, del) {
        (0, 0) => String::new(),
        (_, 0) => format!("+{}", thousands(add)),
        (0, _) => format!("−{}", thousands(del)),
        _ => format!("+{} −{}", thousands(add), thousands(del)),
    }
}

/// COUNT and THING: `1 file`, `1,204 files`.
pub(super) fn counted(count: usize, thing: &str) -> String {
    let plural = if count == 1 { "" } else { "s" };

    format!("{} {thing}{plural}", thousands(count))
}

#[cfg(test)]
#[path = "chat_sections_row_tests.rs"]
mod tests;
