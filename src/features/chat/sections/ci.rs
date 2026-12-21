//! A run of CI: the cause of a red job first, then every job with its time as a bar.

use std::rc::Rc;

use ratatui::text::Span;

use super::Site;
use super::body::Body;
use super::row::{Closed, Verdict, clock_text, counted};
use super::shell::{OUTPUT, said};
use crate::domain::outcome::causes::Cause;
use crate::domain::outcome::ci::{Job, Seen};
use crate::features::chat::run::{CiLog, Run};
use crate::ui::padding::spaces;
use crate::ui::theme;

/// Columns of a job's name, of its time, of the longest bar.
const NAME: usize = 22;
const TIME: usize = 8;
const BAR: usize = 40;

/// The jobs as RUN saw them last.
fn last_jobs(site: &Site<'_>, run: &Run) -> Vec<Job> {
    let mut jobs = run
        .calls
        .iter()
        .rev()
        .map(|call| call.ci_log(&site.thread.id))
        .find(|log| !log.0.is_empty())
        .map_or_default(|log| log.0.clone());

    jobs.sort_by_key(|job| (job.seen, std::cmp::Reverse(job.secs)));

    jobs
}

pub(super) fn closed(site: &Site<'_>, run: &Run) -> Closed {
    let jobs = last_jobs(site, run);
    let running = site.running(run);

    let what = if run.class.same.chars().all(|letter| letter.is_ascii_digit()) && !run.class.same.is_empty() {
        format!("PR {}", run.class.same)
    } else {
        "the branch".to_string()
    };

    let row = Closed::new("ci", what);

    if jobs.is_empty() {
        return match run.last() {
            _ if running => row.quote("waits for its jobs").verdict(Verdict::Runs),
            Some(call) => Closed::new("ci", said(call)).stands(call.ended().words().unwrap_or_default()),
            None => row,
        };
    }

    let of = |seen: Seen| jobs.iter().filter(|job| job.seen == seen).collect::<Vec<_>>();
    let (red, waits) = (of(Seen::Red), of(Seen::Waits));
    let green = jobs.len() - red.len() - waits.len();
    let names = |jobs: &[&Job]| jobs.iter().map(|job| job.name.as_str()).collect::<Vec<_>>().join(", ");
    let fact = format!("{green} of {} green", jobs.len());

    if let Some(job) = red.first() {
        let cause = first_cause(site, run).unwrap_or_else(|| "failed".into());

        let more = if red.len() > 1 {
            format!(" and {}", counted(red.len() - 1, "more job"))
        } else {
            String::new()
        };

        return row
            .quote(&format!("{}: {cause}{more}", job.name))
            .fact(fact)
            .verdict(Verdict::of(false, run.stale));
    }

    if !waits.is_empty() {
        let row = row.quote(&format!("waits for {}", names(&waits))).fact(fact);

        return if running { row.verdict(Verdict::Runs) } else { row };
    }

    row.quote(&format!("all {}", counted(jobs.len(), "job")))
        .verdict(Verdict::of(true, run.stale))
}

/// What the last log the agent fetched says about the red jobs: older looks may be fixed by now.
fn last_causes(site: &Site<'_>, run: &Run) -> Vec<Cause> {
    let logs: Vec<Rc<CiLog>> = run.calls.iter().map(|call| call.ci_log(&site.thread.id)).collect();
    let Some(at) = logs.iter().rposition(|log| !log.1.is_empty()) else {
        return Vec::new();
    };

    // a later look with other red jobs: the log tells of jobs the row no longer shows
    let later = red_of_last(&logs[at + 1..]);
    if later.is_some() && later != red_of_last(&logs[..=at]) {
        return Vec::new();
    }

    logs[at].1.clone()
}

/// The names of the red jobs in the last of LOGS that has jobs.
fn red_of_last(logs: &[Rc<CiLog>]) -> Option<Vec<&str>> {
    let log = logs.iter().rev().find(|log| !log.0.is_empty())?;
    let mut red: Vec<&str> = log
        .0
        .iter()
        .filter(|job| job.seen == Seen::Red)
        .map(|job| job.name.as_str())
        .collect();

    red.sort_unstable();

    Some(red)
}

fn first_cause(site: &Site<'_>, run: &Run) -> Option<String> {
    last_causes(site, run).into_iter().next().map(|cause| cause.title)
}

pub(super) fn body(site: &Site<'_>, run: &Run, body: &mut Body<'_, '_>) {
    let jobs = last_jobs(site, run);
    let Some(last) = run.last() else { return };

    if jobs.is_empty() {
        body.output(OUTPUT + run.calls.len() - 1, last, 12);
        return;
    }

    if jobs.iter().any(|job| job.seen == Seen::Red) {
        super::checked::causes(&last_causes(site, run), body);
    }

    let longest = jobs.iter().map(|job| job.secs).max().unwrap_or(0).max(1);
    let wide = BAR.min(body.room().saturating_sub(NAME + TIME + 4));

    body.label(format!("all {}", counted(jobs.len(), "job")));

    for job in &jobs {
        one_job(job, longest, wide, body);
    }
}

fn one_job(job: &Job, longest: u64, wide: usize, body: &mut Body<'_, '_>) {
    let verdict = match job.seen {
        Seen::Red => Verdict::Red,
        Seen::Waits => Verdict::Runs,
        Seen::Green => Verdict::Green,
    };

    let bar = usize::try_from(job.secs * wide as u64 / longest).unwrap_or(0);

    let time = if job.secs == 0 {
        String::new()
    } else {
        clock_text(job.secs * 1000)
    };

    let name = Span::raw(job.name.as_str()).width();

    body.line(vec![
        Span::styled(job.name.clone(), theme::text()),
        Span::raw(spaces(NAME.saturating_sub(name).max(1))),
        Span::styled(format!("{time:<TIME$}"), theme::muted()),
        Span::styled("━".repeat(bar), theme::line()),
        Span::raw(if bar > 0 { " " } else { "" }),
        verdict.span(),
    ]);

    if !job.url.is_empty() {
        body.link(0, name, job.url.clone());
    }
}

#[cfg(test)]
#[path = "chat_sections_ci_tests.rs"]
mod tests;
