//! A message of an agent to another one: who, the subject, the scores; open, the last rounds side
//! by side and the points as an outline.

use ratatui::style::{Color, Modifier};
use ratatui::text::Span;

use super::body::Body;
use super::edited::cut_part;
use super::row::{Closed, VERB, WIDE, counted};
use super::{Drawn, Hit, Site};
use crate::domain::chat::clock;
use crate::domain::outcome::letter::{Block, Letter, Point, Score, letter};
use crate::features::chat::memo;
use crate::ui::padding::spaces;
use crate::ui::text_wrap::cut_spans;
use crate::ui::theme;

/// Rows of a text, points an open message shows.
const TEXT_ROWS: usize = 4;
const POINTS: usize = 5;
/// Earlier rounds next to the scores.
const ROUNDS: usize = 2;
/// The parts behind the points: the other points, the rest of text i.
const MORE_POINTS: usize = 90_030;
const REST: usize = 10_000;
/// Columns of a score's name, of a value.
const NAME: usize = 24;
const VALUE: usize = 4;

/// A message of agent FROM to agents.
#[derive(Clone, Debug, Default)]
pub(crate) struct Message {
    pub from: String,
    pub to: Vec<String>,
    pub text: String,
    pub ts: u64,
    pub key: usize,
    letter: Letter,
    /// The same scores of the rounds before, the oldest first.
    rounds: Vec<Vec<Score>>,
}

impl Message {
    /// BEFORE: the last message of the same agent to the same ones that has scores.
    pub(crate) fn new(
        from: &str,
        to: &[String],
        text: &str,
        (ts, key): (u64, usize),
        before: Option<&Message>,
    ) -> Self {
        let letter = letter(text);
        let same = before.filter(|old| letter.scores_same(&old.letter));

        let mut rounds = same.map_or_default(|old| {
            let mut rounds = old.rounds.clone();

            rounds.push(old.letter.scores.clone());

            rounds
        });

        rounds.drain(..rounds.len().saturating_sub(ROUNDS));

        Self {
            from: from.to_string(),
            to: to.to_vec(),
            text: text.to_string(),
            ts,
            key,
            letter,
            rounds,
        }
    }

    pub(crate) fn has_scores(&self) -> bool {
        !self.letter.scores.is_empty()
    }

    /// What it says to the owner is open from the start.
    fn is_open(&self, site: &Site<'_>) -> bool {
        let to_owner = self.to.iter().any(|name| name == "owner");

        site.fold.all_runs || site.fold.runs.contains(&self.key) != to_owner
    }

    /// `60 → 64 of 80`, without a scale `scores 60 → 64`, without scores the count of its points.
    fn result(&self) -> String {
        let total = |scores: &[Score]| scores.iter().map(|score| score.value).sum::<u32>();

        if self.has_scores() {
            let now = total(&self.letter.scores);
            let was = self
                .rounds
                .last()
                .map_or_default(|round| format!("{} → ", total(round)));
            let of: Option<u32> = self.letter.scores.iter().map(|score| score.of).sum();

            return match of {
                Some(of) => format!("{was}{now} of {of}"),
                None => format!("scores {was}{now}"),
            };
        }

        match self.letter.points() {
            0 | 1 => String::new(),
            points => counted(points, "point"),
        }
    }

    fn closed(&self, site: &Site<'_>, color: Color) -> Closed {
        let name = cut_spans(vec![Span::raw(self.from.clone())], VERB - 1);
        let name: String = name.iter().map(|span| span.content.as_ref()).collect();
        let mut row = Closed::new("", self.letter.subject.as_str()).fact(self.result());

        row.verb = Span::styled(name, theme::fg(color).add_modifier(Modifier::BOLD));
        row.time = clock(self.ts);

        // 2 agents on a small screen: who else would it be for
        if site.width >= WIDE || site.thread.models.len() > 2 {
            let to = format!("to {}   ", self.to.join(", "));

            row.object.insert(0, Span::styled(to, theme::muted()));
        }

        row
    }
}

pub(in crate::features::chat) fn draw(site: &Site<'_>, drawn: &mut Drawn, message: &Message, color: Color) {
    let open = message.is_open(site);
    let row = message.closed(site, color);

    drawn.hits.insert(drawn.rows.len(), Hit::Run(message.key));
    drawn.rows.push(row.row(&site.margin, site.width, open));

    if !open {
        return;
    }

    let mut body = Body::new(site, message.key);

    body.gap();
    scores(message, &mut body);
    outline(&message.letter.blocks, &mut body);
    body.trim();
    body.finish(drawn);
}

fn scores(message: &Message, body: &mut Body<'_, '_>) {
    let scores = &message.letter.scores;
    let Some(first) = scores.first() else { return };
    let of = first.of.filter(|of| scores.iter().all(|score| score.of == Some(*of)));

    let sides = if body.room() >= WIDE && scores.len() > TEXT_ROWS {
        2
    } else {
        1
    };

    if !message.rounds.is_empty() || of.is_some() {
        let before = if message.rounds.is_empty() {
            ""
        } else {
            "earlier rounds → now"
        };

        let scale = of.map_or_default(|of| format!("out of {of}"));
        let note = [before, scale.as_str()].into_iter().filter(|part| !part.is_empty());

        body.label(note.collect::<Vec<_>>().join(" · "));
    }

    for pair in scores.chunks(sides).enumerate() {
        let (at, pair) = (pair.0 * sides, pair.1);
        let mut row = Vec::new();

        for (i, score) in pair.iter().enumerate() {
            row.extend(score_spans(message, at + i, score));
            row.push(Span::raw(spaces(8)));
        }

        body.line(row);
    }

    body.gap();
}

/// `fatigue   5  6  7  ━━━━━━━━──`
fn score_spans(message: &Message, at: usize, score: &Score) -> Vec<Span<'static>> {
    let mut name = cut_spans(vec![Span::styled(score.name.clone(), theme::text())], NAME);
    let used: usize = name.iter().map(Span::width).sum();

    name.push(Span::raw(spaces(NAME - used)));

    name.extend(message.rounds.iter().map(|round| {
        let value = round.get(at).map_or(0, |old| old.value);

        Span::styled(format!("{value:>VALUE$}"), theme::muted())
    }));

    name.push(Span::styled(format!("{:>VALUE$}", score.value), theme::bold()));

    if let Some(of) = score.of.filter(|of| *of > 0) {
        let full = usize::try_from(score.value * 10 / of).unwrap_or(0).min(10);

        name.push(Span::raw("  "));
        name.push(Span::styled("━".repeat(full), theme::text()));

        // a thin rest: the bar reads right also where the 2 colors are close
        name.push(Span::styled("─".repeat(10 - full), theme::line()));
    }

    name
}

fn outline(blocks: &[Block], body: &mut Body<'_, '_>) {
    let points = blocks.iter().filter(|block| matches!(block, Block::Point(_))).count();
    let all = points <= POINTS + 1 || body.is_open(MORE_POINTS, false);
    let mut seen = 0;

    for (i, block) in blocks.iter().enumerate() {
        match block {
            Block::Text(text) => {
                let rows = memo::markdown(text, body.site.width, &body.prefix(2));

                cut_part(body, REST + i, rows, TEXT_ROWS);
                body.gap();
            }
            Block::Point(point) => {
                seen += 1;

                point_rows(point, i, all || seen <= POINTS, body);

                let last = !matches!(blocks.get(i + 1), Some(Block::Point(_)));

                end_points(last, (seen, points, all), body);
            }
        }
    }
}

/// Behind the LAST point of a list a gap, behind the last one shown the way to the others.
fn end_points(last: bool, (seen, points, all): (usize, usize, bool), body: &mut Body<'_, '_>) {
    let end = seen == points;

    if end && points > POINTS + 1 {
        body.more(MORE_POINTS, all, &format!("{} more points", points - POINTS));
    }

    if end || last && (all || seen <= POINTS) {
        body.gap();
    }
}

fn point_rows(point: &Point, part: usize, shown: bool, body: &mut Body<'_, '_>) {
    if !shown {
        return;
    }

    let name = if point.name.is_empty() {
        String::new()
    } else {
        format!("{:<8} ", point.name)
    };

    let room = body.room().saturating_sub(2 + Span::raw(name.as_str()).width());
    let cut = Span::raw(point.title.as_str()).width() > room;
    let left = vec![
        Span::styled(name, theme::muted()),
        Span::styled(point.title.clone(), theme::text()),
    ];

    if point.detail.is_empty() && !cut {
        body.line([vec![Span::styled("· ", theme::muted())], left].concat());
        return;
    }

    let open = body.is_open(part, false);

    body.head(part, open, left, "");

    if open {
        let whole = if cut {
            format!("{}\n{}", point.title, point.detail)
        } else {
            point.detail.clone()
        };

        let prefix = body.prefix(4);

        body.rows.extend(memo::markdown(whole.trim(), body.site.width, &prefix));
        body.gap();
    }
}

#[cfg(test)]
#[path = "chat_sections_message_tests.rs"]
mod tests;
