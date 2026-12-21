//! A message of an agent as an outline: its subject, its scores, its points. Read from the text as
//! it is: what has no clear shape stays text.

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Letter {
    pub subject: String,
    pub scores: Vec<Score>,
    pub blocks: Vec<Block>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Score {
    pub name: String,
    pub value: u32,
    /// What it is out of. None: the text does not say.
    pub of: Option<u32>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Block {
    /// Markdown.
    Text(String),
    Point(Point),
}

/// One entry of a list: `U1`, its first sentence, the rest.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Point {
    pub name: String,
    pub title: String,
    pub detail: String,
}

/// Columns a title may have to be the 1st sentence of its point.
const TITLE: usize = 160;
/// From this many on, a list of scores is a table.
const TABLE: usize = 3;

pub(crate) fn letter(text: &str) -> Letter {
    let lines: Vec<&str> = text.trim().lines().collect();
    let first = lines.first().copied().unwrap_or_default();
    let (subject, whole) = sentence(&plain(first));
    let (scores, used) = scores(&lines);

    // a 1st line that is all in the subject is not said again
    let from = usize::from(whole && !used.contains(&0) && point_start(first).is_none());

    let mut reading = Reading::default();

    for (i, line) in lines.iter().enumerate().skip(from) {
        if !used.contains(&i) {
            reading.line(line);
        }
    }

    Letter {
        subject,
        scores,
        blocks: reading.finish(),
    }
}

impl Letter {
    pub(crate) fn points(&self) -> usize {
        self.blocks
            .iter()
            .filter(|block| matches!(block, Block::Point(_)))
            .count()
    }

    /// The same things were scored in OTHER.
    pub(crate) fn scores_same(&self, other: &Letter) -> bool {
        let names =
            |letter: &Letter| -> Vec<String> { letter.scores.iter().map(|score| score.name.to_lowercase()).collect() };

        !self.scores.is_empty() && names(self) == names(other)
    }
}

#[derive(Default)]
struct Reading {
    blocks: Vec<Block>,
    text: String,
    /// The point that still takes lines.
    point: Option<Point>,
    in_code: bool,
}

impl Reading {
    fn line(&mut self, line: &str) {
        let fence = line.trim_start().starts_with("```");

        if self.in_code || fence {
            self.in_code ^= fence;
            self.add(line);
            return;
        }

        if let Some((name, rest)) = point_start(line) {
            self.close();

            let (title, _) = sentence(&plain(rest));
            let detail = detail_of(rest, &title);

            self.point = Some(Point { name, title, detail });
            return;
        }

        // a line at the left edge behind an empty one is not the point's any more
        if !line.starts_with([' ', '\t']) && !line.trim().is_empty() {
            self.close_point();
        }

        self.add(line);
    }

    fn add(&mut self, line: &str) {
        let line = if self.point.is_some() { line.trim() } else { line };
        let target = self.point.as_mut().map_or(&mut self.text, |point| &mut point.detail);

        if !target.is_empty() || !line.trim().is_empty() {
            target.push_str(line);
            target.push('\n');
        }
    }

    fn close_point(&mut self) {
        if let Some(mut point) = self.point.take() {
            point.detail = point.detail.trim().to_string();
            self.blocks.push(Block::Point(point));
        }
    }

    fn close(&mut self) {
        self.close_point();

        let text = std::mem::take(&mut self.text);

        if !text.trim().is_empty() {
            self.blocks.push(Block::Text(text.trim_end().to_string()));
        }
    }

    fn finish(mut self) -> Vec<Block> {
        self.close();

        self.blocks
    }
}

/// The name of the point LINE starts (`U1`, `2`, nothing for a dash) and the line behind it.
fn point_start(line: &str) -> Option<(String, &str)> {
    if let Some(rest) = line.strip_prefix("- ").or_else(|| line.strip_prefix("* ")) {
        return Some(named(rest, true).unwrap_or((String::new(), rest)));
    }

    named(line, false)
}

/// LINE starts with a name: `3.`, `U1:`, `U1 ·`; behind a list dash (LISTED) also a bare `U1`.
fn named(line: &str, listed: bool) -> Option<(String, &str)> {
    let line = line.trim_start_matches('#').trim_start();
    let bare = line.trim_start_matches('*');
    let end = bare.find(|letter: char| !letter.is_ascii_alphanumeric() && letter != '-')?;
    let (name, after) = bare.split_at(end);
    let rest = after.strip_prefix([')', '.', ':']).unwrap_or(after);
    let spaced = rest.trim_start_matches("**").strip_prefix(' ')?;
    let body = spaced.trim_start_matches(['·', ' ', '—', '–']);

    // "3 files" and "V8 is fast" are prose: a name needs a mark behind it
    let marked = listed || rest.len() < after.len() || spaced.starts_with(['·', '—', '–']);
    let numbered = name.len() < 4 && name.chars().all(|letter| letter.is_ascii_digit()) && !after.starts_with(' ');
    let digits = name.chars().any(|letter| letter.is_ascii_digit());
    let coded = marked && name.len() < 8 && digits && name.starts_with(|letter: char| letter.is_ascii_uppercase());

    (!body.is_empty() && (numbered || coded)).then(|| (name.to_string(), body))
}

/// The 1st sentence of TEXT. True: it is all of TEXT.
fn sentence(text: &str) -> (String, bool) {
    let end = [". ", ": ", "; "]
        .iter()
        .filter_map(|mark| text.find(mark))
        .filter(|at| (12..TITLE).contains(at))
        .min();

    match end {
        Some(at) => (text[..at].to_string(), false),
        None => (text.trim_end_matches(['.', ':']).to_string(), true),
    }
}

/// What REST says behind its TITLE.
fn detail_of(rest: &str, title: &str) -> String {
    let after = plain(rest);
    let after = after.strip_prefix(title).unwrap_or_default();

    let mut detail = after.trim_start_matches(['.', ':', ';', ' ']).to_string();

    if !detail.is_empty() {
        detail.push('\n');
    }

    detail
}

/// LINE without the marks of markdown.
fn plain(line: &str) -> String {
    line.trim_start_matches(['#', ' ']).replace("**", "").replace('`', "")
}

/// The scores LINES give, and the lines that say nothing else.
fn scores(lines: &[&str]) -> (Vec<Score>, Vec<usize>) {
    let in_line = lines
        .iter()
        .enumerate()
        .map(|(i, line)| (line_scores(line), vec![i]))
        .find(|(scores, _)| scores.len() >= TABLE);

    in_line.or_else(|| list_scores(lines)).unwrap_or_default()
}

/// `Scores: fatigue 5 (was 4) · look 8/10 · fit 9`.
fn line_scores(line: &str) -> Vec<Score> {
    let line = plain(line);
    let Some((head, body)) = line.split_once(':') else {
        return Vec::new();
    };
    if !says_scores(head) {
        return Vec::new();
    }

    let of = head
        .split_once("out of ")
        .and_then(|(_, rest)| number(rest))
        .map(|(of, _)| of);

    let parts: Vec<Option<Score>> = body
        .split(['·', ';', ',', '|'])
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .map(|part| score(part).filter(|(_, rest)| rest.is_empty()).map(|(score, _)| score))
        .collect();

    // a part that is no score: the line says more than a table can
    let known: Option<Vec<Score>> = parts.into_iter().collect();

    known
        .unwrap_or_default()
        .into_iter()
        .map(|score| Score {
            of: score.of.or(of),
            ..score
        })
        .collect()
}

fn says_scores(head: &str) -> bool {
    head.len() < 160
        && head
            .split(|letter: char| !letter.is_alphanumeric())
            .any(|word| ["score", "scores", "rating", "ratings"].contains(&word.to_lowercase().as_str()))
}

/// 3 entries of a list or more, each `name 7/10`; under a heading that says scores `name: 7` too.
fn list_scores(lines: &[&str]) -> Option<(Vec<Score>, Vec<usize>)> {
    let mut found = Vec::new();
    let mut used = Vec::new();
    let mut headed = None;

    for (i, line) in lines.iter().enumerate() {
        let text = plain(line.trim_start());
        if text.is_empty() {
            continue;
        }

        let entry = entry_score(&text, headed.is_some());

        if let Some((score, alone)) = entry {
            found.push(score);
            used.extend(alone.then_some(i));
        } else if found.len() >= TABLE {
            break;
        } else {
            found.clear();
            used.clear();
            headed = says_scores(&text).then_some(i);
        }
    }

    used.extend(headed.filter(|_| used.len() == found.len()));

    (found.len() >= TABLE).then_some((found, used))
}

/// The score entry TEXT of a list gives. True: it says nothing else.
fn entry_score(text: &str, headed: bool) -> Option<(Score, bool)> {
    let body = text.trim_start_matches(['-', '*', '|', ' ']);
    let digits = body.trim_start_matches(|letter: char| letter.is_ascii_digit());
    let body = digits.strip_prefix(['.', ')']).map_or(body, str::trim_start);
    let (score, rest) = score(body)?;

    (score.of.is_some() || headed).then(|| (score, rest.trim_matches(['|', ' ']).is_empty()))
}

/// `Data safety: 7/10 (was 6). Rest` → the score, `Rest`.
fn score(text: &str) -> Option<(Score, &str)> {
    let at = text.find(|letter: char| letter.is_ascii_digit())?;
    let name = text[..at].trim_matches([' ', ':', '|', '=', '-', '–']);
    let (value, rest) = number(&text[at..])?;
    let scale = rest.trim_start();
    let scale = scale.strip_prefix('/').or_else(|| scale.strip_prefix("of "));
    let of = scale.and_then(|scale| number(scale.trim_start()));
    let rest = of.map_or(rest, |(_, rest)| rest).trim_start();

    let rest = match rest.strip_prefix('(').and_then(|inner| inner.split_once(')')) {
        Some((inner, after)) if inner.starts_with("was ") => after,
        _ => rest,
    };
    // `3 files`, `5 of them`: a count, no score
    if rest.starts_with(|letter: char| letter.is_alphanumeric()) || !is_name(name) {
        return None;
    }

    let of = of.map(|(of, _)| of);
    let score = Score {
        name: name.to_string(),
        value,
        of,
    };

    (value <= of.unwrap_or(10)).then(|| (score, rest.trim_start_matches(['.', ',', ' '])))
}

fn is_name(name: &str) -> bool {
    let counter = [
        "round", "step", "version", "line", "lines", "point", "points", "item", "fix", "draft", "plan", "phase",
    ];
    let known = name.to_lowercase();

    (2..=40).contains(&name.chars().count()) && !counter.contains(&known.as_str()) && !name.contains(['(', '→', '/'])
}

/// The number TEXT starts with (at most 3 digits), and the rest.
fn number(text: &str) -> Option<(u32, &str)> {
    let end = text.find(|letter: char| !letter.is_ascii_digit()).unwrap_or(text.len());
    if !(1..=3).contains(&end)
        || text[end..].starts_with('.') && text[end + 1..].starts_with(|next: char| next.is_ascii_digit())
    {
        return None;
    }

    Some((text[..end].parse().ok()?, &text[end..]))
}

#[cfg(test)]
#[path = "outcome_letter_tests.rs"]
mod tests;
