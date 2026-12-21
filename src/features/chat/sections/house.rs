//! The rows of codehead's own checks after a turn: 1 row for every green check, 1 per red one
//! with its cause. They never open by themselves. A running or lost round has nothing to open.

use super::body::Body;
use super::checked;
use super::row::{Closed, Verdict, clock_text, counted, thousands};
use super::{Clock, Site};
use ratatui::text::Span;

use crate::engine::checks::{Run, State};
use crate::features::chat::{Drawn, Hit, House};
use crate::ui::theme;

/// Lines of a red check's digest when it named 0 cause codehead knows.
const DIGEST: usize = 12;

/// The rows of HOUSE.
pub(in crate::features::chat) fn draw_house(site: &Site<'_>, drawn: &mut Drawn, house: &House) {
    if house.is_lost() {
        if house.running.is_empty() {
            return;
        }

        let row = Closed {
            still: true,
            ..Closed::new("checked", labels(house.running.iter().map(|kind| kind.label())))
                .stands("codehead quit before it ended")
        };

        drawn.rows.push(row.row(&site.margin, site.width, false));
        return;
    }

    if house.is_running() {
        running(site, drawn, house);
        return;
    }

    let green: Vec<&Run> = house.runs.iter().filter(|run| run.state != State::Fail).collect();

    if !green.is_empty() {
        let mut row = Closed::new("checked", labels(green.iter().map(|run| run.kind.label())));

        if let Some(passed) = passed(&green) {
            row = row.fact(passed);
        }

        row = by_codehead(house, row.verdict(verdict(house, true)));
        row.time = seconds(&green);
        push(site, drawn, house.key, &row);
        green_body(site, drawn, house.key, &green);
    }

    for (i, run) in house.red() {
        red(site, drawn, house, (house.key + 1 + i, run));
    }
}

fn running(site: &Site<'_>, drawn: &mut Drawn, house: &House) {
    let mut row = by_codehead(
        house,
        Closed::new("checking", labels(house.running.iter().map(|kind| kind.label()))),
    )
    .verdict(Verdict::Runs);

    row.still = true;
    row.time = clock_text(crate::engine::now_ms().saturating_sub(house.started));
    drawn.clocks.push(Clock {
        row: drawn.rows.len(),
        end: site.width,
        item: site.item,
        stale_at: 0,
    });
    drawn.rows.push(row.row(&site.margin, site.width, false));
}

/// The open green row under fold KEY: each of the GREEN checks, its command and what it counted.
fn green_body(site: &Site<'_>, drawn: &mut Drawn, key: usize, green: &[&Run]) {
    if !site.fold.run(key) {
        return;
    }

    let mut body = Body::new(site, key);

    body.gap();

    for run in green {
        let passed = run
            .passed
            .map(|passed| format!("{} passed, ", thousands(passed as usize)));
        let right = format!(
            "{}{}",
            passed.unwrap_or_default(),
            clock_text((run.seconds * 1000.0) as u64)
        );

        body.split(
            vec![
                Span::styled(format!("{:<8}", run.kind.label()), theme::muted()),
                Span::styled(run.command.clone(), theme::text()),
            ],
            &right,
        );
    }

    body.trim();
    body.finish(drawn);
}

/// A red RUN under fold KEY: its cause on the row, every cause when open.
fn red(site: &Site<'_>, drawn: &mut Drawn, house: &House, (key, run): (usize, &Run)) {
    let open = site.fold.run(key);
    let count = run.failed.map_or_else(
        || counted(run.causes.len().max(1), "error"),
        |failed| format!("{} failed", thousands(failed as usize)),
    );

    let row = match run.causes.first() {
        Some(first) => Closed::new("checked", run.kind.label()).quote(&first_cause(&first.title, run.causes.len())),
        None => Closed::new("checked", run.kind.label()).quote(run.digest.lines().next().unwrap_or(&run.note)),
    };

    let mut row = by_codehead(house, row.fact(count)).verdict(verdict(house, false));

    row.time = clock_text((run.seconds * 1000.0) as u64);
    push(site, drawn, key, &row);

    if !open {
        return;
    }

    let mut body = Body::new(site, key);

    body.gap();

    if run.causes.is_empty() {
        body.long(0, &run.digest, DIGEST);
    } else {
        checked::causes(&run.causes, &mut body);
    }

    body.trim();
    body.finish(drawn);
}

fn push(site: &Site<'_>, drawn: &mut Drawn, key: usize, row: &Closed) {
    drawn.hits.insert(drawn.rows.len(), Hit::Run(key));
    drawn.rows.push(row.row(&site.margin, site.width, site.fold.run(key)));
}

fn by_codehead(house: &House, row: Closed) -> Closed {
    let row = if house.moved {
        row.fact("files changed while it ran")
    } else {
        row
    };

    row.fact("by codehead")
}

/// Grey once a file changed: during the round or after it.
fn verdict(house: &House, good: bool) -> Verdict {
    Verdict::of(good, house.moved || house.stale)
}

/// `this block is too nested and 2 more causes`.
fn first_cause(title: &str, causes: usize) -> String {
    match causes {
        0 | 1 => title.to_string(),
        count => format!("{title} and {}", counted(count - 1, "more cause")),
    }
}

/// `tests, lint, format`.
fn labels<'kind>(labels: impl Iterator<Item = &'kind str>) -> String {
    labels.collect::<Vec<_>>().join(", ")
}

/// `2,058 passed` of the tests among RUNS.
fn passed(runs: &[&Run]) -> Option<String> {
    let passed: u64 = runs.iter().filter_map(|run| run.passed).sum();

    (passed > 0).then(|| format!("{} passed", thousands(passed as usize)))
}

/// The round ran 1 check after the other: their times add up.
fn seconds(runs: &[&Run]) -> String {
    let seconds: f64 = runs.iter().map(|run| run.seconds).sum();

    clock_text((seconds * 1000.0) as u64)
}
