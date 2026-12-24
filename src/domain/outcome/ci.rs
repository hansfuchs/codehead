//! The jobs of a CI run, from what `gh pr checks` and `gh run watch` print.

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Seen {
    Red,
    Waits,
    Green,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Job {
    pub name: String,
    pub seen: Seen,
    /// How long it took, 0: not told.
    pub secs: u64,
    pub url: String,
}

/// `5m12s`, `1h2m`, `48s` in seconds.
fn seconds(text: &str) -> u64 {
    let (mut sum, mut number) = (0, 0);

    for letter in text.chars() {
        match (letter.to_digit(10), letter) {
            (Some(digit), _) => number = number * 10 + u64::from(digit),
            (None, 'h') => sum += std::mem::take(&mut number) * 3600,
            (None, 'm') => sum += std::mem::take(&mut number) * 60,
            (None, 's') => sum += std::mem::take(&mut number),
            _ => return 0,
        }
    }

    sum
}

fn seen(word: &str) -> Option<Seen> {
    match word {
        "pass" | "✓" | "skipping" => Some(Seen::Green),
        "fail" | "X" | "cancel" => Some(Seen::Red),
        "pending" | "*" => Some(Seen::Waits),
        _ => None,
    }
}

/// `rust macos<tab>fail<tab>6m40s<tab>https://…`.
fn check_line(line: &str) -> Option<Job> {
    let mut cells = line.split('\t');
    let name = cells.next()?.trim().to_string();
    let seen = seen(cells.next()?.trim())?;

    Some(Job {
        name,
        seen,
        secs: seconds(cells.next().unwrap_or_default().trim()),
        url: cells.next().unwrap_or_default().trim().to_string(),
    })
}

/// `✓ rust ubuntu in 5m12s (ID 123)`.
fn watch_line(line: &str) -> Option<Job> {
    let (mark, rest) = line.split_once(' ')?;
    let seen = seen(mark)?;
    let (rest, _) = rest.split_once(" (ID ")?;
    let (name, time) = rest.rsplit_once(" in ").unwrap_or((rest, ""));

    Some(Job {
        name: name.trim().to_string(),
        seen,
        secs: seconds(time.trim()),
        url: String::new(),
    })
}

/// 2 workflows may each have a job `test`: their links tell them apart. A watched run prints 0 link.
fn same(known: &Job, job: &Job) -> bool {
    known.name == job.name && (known.url == job.url || known.url.is_empty() || job.url.is_empty())
}

/// The jobs OUTPUT tells of: each once, as it was printed last.
pub(crate) fn jobs(output: &str) -> Vec<Job> {
    let mut jobs: Vec<Job> = Vec::new();

    for job in output
        .lines()
        .filter_map(|line| check_line(line).or_else(|| watch_line(line)))
    {
        match jobs.iter_mut().find(|known| same(known, &job)) {
            Some(known) => *known = job,
            None => jobs.push(job),
        }
    }

    jobs
}

#[cfg(test)]
#[path = "outcome_ci_tests.rs"]
mod tests;
