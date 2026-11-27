//! When benches run and the run itself: which benches the change makes due, the automatic run
//! after an idle turn, `B`, the ship gate's items. 1 run per thread at a time; a request during
//! a run → 1 more run after it.

use std::collections::HashMap;
use std::path::Path;
use std::sync::Mutex;
use std::time::Duration;

use super::checkout;
use super::measure::Sides;
use super::verdict::{Outcome, judge};
use super::{Bench, Config, config, glob, machine, measure};
use crate::engine::checks::{self, Ledger, State};

/// Max. wait for the machine's builds to end before a measurement.
const QUIET_PATIENCE: Duration = Duration::from_mins(30);

/// Threads with a bench run under way in this process → another run is due after it.
static RUNNING: Mutex<Option<HashMap<String, bool>>> = Mutex::new(None);

fn with<T>(apply: impl FnOnce(&mut HashMap<String, bool>) -> T) -> T {
    let mut guard = RUNNING.lock().unwrap_or_else(std::sync::PoisonError::into_inner);

    apply(guard.get_or_insert_with(HashMap::new))
}

/// Why benches are due, and which.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Due {
    /// `bench.toml`: None = 0 file, Err = does not parse.
    pub config: Option<Result<Config, String>>,
    /// The benches the change makes due, by name.
    pub names: Vec<String>,
    /// The classifier group or the flow that marks the change perf-relevant ("": none).
    pub perf: String,
    /// The changed files of the perf-relevant groups (all changed files for the flow).
    pub perf_files: Vec<String>,
}

/// What makes thread ID's benches due in DIR now.
pub(crate) fn due(id: &str, dir: &Path) -> Due {
    let base = checks::base_commit(dir).unwrap_or_else(|| "HEAD".into());
    let changed = checks::changed_files(dir, &base);
    let groups = crate::domain::changes::rank::cached(id).map_or_default(|rank| rank.groups);
    let perf_flow = crate::engine::store::load(id).is_some_and(|thread| performance_flow(&thread));

    due_of(config::load(dir), &changed, &groups, perf_flow)
}

fn performance_flow(thread: &crate::engine::store::Thread) -> bool {
    thread
        .flows
        .values()
        .chain(thread.flow.iter())
        .any(|state| state.flow == "performance")
}

/// The pure part of `due`: CONFIG, the CHANGED files, the classifier's GROUPS, the flow.
pub(crate) fn due_of(
    config: Option<Result<Config, String>>,
    changed: &[String],
    groups: &[crate::domain::changes::rank::Group],
    perf_flow: bool,
) -> Due {
    let perf_groups: Vec<_> = groups
        .iter()
        .filter(|group| group.perf && group.files.iter().any(|file| changed.contains(&file.path)))
        .collect();

    let (perf, perf_files) = if perf_flow {
        ("the performance flow".to_string(), changed.to_vec())
    } else {
        let titles: Vec<&str> = perf_groups.iter().map(|group| group.title.as_str()).collect();
        let files = perf_groups
            .iter()
            .flat_map(|group| group.files.iter().map(|file| file.path.clone()))
            .filter(|path| changed.contains(path))
            .collect();

        (titles.join(", "), files)
    };

    let names = match &config {
        Some(Ok(confirmed)) => confirmed
            .bench
            .iter()
            .filter(|(_, bench)| relevant(bench, changed, &perf_files, perf_flow))
            .map(|(name, _)| name.clone())
            .collect(),
        _ => Vec::new(),
    };

    Due {
        config,
        names,
        perf,
        perf_files,
    }
}

/// BENCH is due: a changed file matches its paths; 0 paths and a perf-relevant change; the flow.
fn relevant(bench: &Bench, changed: &[String], perf_files: &[String], perf_flow: bool) -> bool {
    if perf_flow {
        return true;
    }

    if bench.paths.is_empty() {
        return !perf_files.is_empty();
    }

    changed.iter().any(|path| glob::any(&bench.paths, path))
}

/// An agent turn of thread ID ended in DIR; IDLE: every agent of the thread is idle now. Due
/// benches whose result is older than the worktree run in the background.
pub(crate) fn after_turn(id: &str, dir: &Path, idle: bool) {
    if !idle || !config::path(dir).is_file() {
        return;
    }

    let (id, dir) = (id.to_string(), dir.to_path_buf());

    // git diff + the tree: off the host's loop
    std::thread::spawn(move || {
        let names = due(&id, &dir).names;

        let Some(tree) = crate::engine::edits::tree(&dir) else {
            return;
        };

        let ledger = checks::load(&id).unwrap_or_default();
        let stale: Vec<String> = names
            .into_iter()
            .filter(|name| ledger.bench(name).is_none_or(|outcome| outcome.tree != tree))
            .collect();

        if !stale.is_empty() {
            start(&id, &dir, stale);
        }
    });
}

/// `B` / the ship gate: NAMES of thread ID run now (empty: the due ones, else every bench). The
/// toast.
pub(crate) fn request(id: &str, dir: &Path, names: Vec<String>) -> Result<String, String> {
    let config = match config::load(dir) {
        Some(Ok(config)) => config,
        Some(Err(error)) => return Err(error),
        None => return Err("0 .codehead/bench.toml: the lead confirms the benches first (`thread` op `bench`)".into()),
    };

    let mut names = if names.is_empty() { due(id, dir).names } else { names };

    if names.is_empty() {
        names = config.bench.keys().cloned().collect();
    }

    if names.is_empty() {
        return Err("bench.toml has 0 bench".into());
    }

    let text = format!("bench: {} (base vs branch, in the background)", names.join(", "));

    start(id, dir, names);

    Ok(text)
}

/// The run of NAMES for thread ID, unless one runs already (then 1 more after it).
fn start(id: &str, dir: &Path, names: Vec<String>) {
    let claimed = with(|running| {
        if let Some(again) = running.get_mut(id) {
            *again = true;
            return false;
        }

        running.insert(id.to_string(), false);
        true
    });

    if !claimed {
        return;
    }

    let (id, dir) = (id.to_string(), dir.to_path_buf());

    std::thread::spawn(move || run_until_settled(&id, &dir, &names));
}

fn run_until_settled(id: &str, dir: &Path, names: &[String]) {
    let mut last = String::new();

    while let Some(tree) = crate::engine::edits::tree(dir) {
        if tree == last {
            break;
        }

        run(id, dir, names, &tree);
        last = tree;

        let again = with(|running| running.insert(id.to_string(), false).unwrap_or_default());

        if !again {
            break;
        }
    }

    with(|running| running.remove(id));
}

/// NAMES of thread ID's benches on tree TREE of DIR; the ledger after each.
pub(crate) fn run(id: &str, dir: &Path, names: &[String], tree: &str) {
    let Some(Ok(config)) = config::load(dir) else { return };
    let base_commit = checks::base_commit(dir).unwrap_or_else(|| "HEAD".into());

    checks::ledger_update(id, |ledger| ledger.bench_running = std::process::id());

    let branch = checkout::branch(dir, id, &base_commit, tree);

    for name in names {
        let Some(bench) = config.bench.get(name) else { continue };

        let outcome = match &branch {
            Ok(worktree) => one(dir, &config, name, bench, &base_commit, worktree, tree),
            Err(error) => Outcome::skipped(name, &bench.cmd, tree, format!("branch: {error}")),
        };

        checks::ledger_update(id, |ledger| record(ledger, outcome));
    }

    checks::ledger_update(id, |ledger| ledger.bench_running = 0);
}

/// OUTCOME replaces the ledger's result of its bench.
fn record(ledger: &mut Ledger, outcome: Outcome) {
    ledger.benches.retain(|old| old.name != outcome.name);
    ledger.benches.push(outcome);
    ledger.benches.sort_by(|left, right| left.name.cmp(&right.name));
}

/// 1 bench: both sides built, the machine quiet, measured, judged.
fn one(
    dir: &Path,
    config: &Config,
    name: &str,
    bench: &Bench,
    base_commit: &str,
    branch: &Path,
    tree: &str,
) -> Outcome {
    let skipped = |note: String| Outcome::skipped(name, &bench.cmd, tree, note);
    let timeout = Duration::from_secs(config.timeout.max(1) * 60);

    if bench.metric != super::Metric::Size && !crate::engine::harnesses::on_path("hyperfine") {
        return skipped("hyperfine not found: install it (https://github.com/sharkdp/hyperfine)".into());
    }

    if let Err(error) = checkout::build(branch, &bench.build, timeout) {
        return skipped(format!("branch {error}"));
    }

    // 1 base worktree per repo: 2 threads never check out 2 commits in it at once
    let held = crate::engine::lock(&checkout::base_lock(dir), true).ok();

    let base = match prepared_base(dir, bench, base_commit, timeout) {
        Ok(base) => base,
        Err(error) => return skipped(format!("base {error}")),
    };

    let machine = crate::engine::lock(&machine::lock_path(), true).ok();

    if let Err(builds) = machine::wait_quiet(QUIET_PATIENCE) {
        return skipped(format!("builds ran for 30 min ({builds}): 0 quiet machine"));
    }

    let root = checkout::repo_dir(dir);
    let sides = Sides {
        root: &root,
        base: &base,
        branch,
    };

    let measured = measure::measure(&sides, bench, config.runs_of(bench), timeout);
    let noisy = !machine::building().is_empty();

    drop(machine);
    drop(held);

    match measured {
        Ok(samples) => judged(config, name, bench, base_commit, tree, &samples, noisy),
        Err(error) => skipped(error),
    }
}

/// The base worktree at COMMIT with BENCH built (the cache: once per commit, build, machine).
fn prepared_base(dir: &Path, bench: &Bench, commit: &str, timeout: Duration) -> Result<std::path::PathBuf, String> {
    let worktree = checkout::base(dir, commit)?;
    let key = checkout::cache_key(
        commit,
        &format!("{}\n{}", bench.build, bench.cmd),
        &machine::fingerprint(),
    );

    if !checkout::base_built(dir, &key) {
        checkout::build(&worktree, &bench.build, timeout)?;
        checkout::mark_base_built(dir, &key);
    }

    Ok(worktree)
}

fn judged(
    config: &Config,
    name: &str,
    bench: &Bench,
    base_commit: &str,
    tree: &str,
    samples: &measure::Samples,
    noisy: bool,
) -> Outcome {
    let (state, base, branch, delta, spread) = judge(&samples.base, &samples.branch, config.threshold);
    let mut facts = Vec::new();

    if let Some(host) = config.remote_host() {
        facts.push(format!("ran here: bench_host ssh:{host} not wired yet"));
    }

    if noisy {
        facts.push("a build started during the measurement".to_string());
    }

    Outcome {
        name: name.to_string(),
        command: bench.cmd.clone(),
        metric: bench.metric,
        state,
        tree: tree.to_string(),
        base_commit: base_commit.to_string(),
        base,
        branch,
        delta,
        noise: spread,
        at: crate::engine::now_ms(),
        note: facts.join(" · "),
    }
}

/// The ship gate's bench items of LEDGER at worktree TREE for the DUE benches: a regression, a
/// due bench with 0 result for TREE.
pub(crate) fn gate_items(ledger: Option<&Ledger>, tree: Option<&str>, due: &[String]) -> Vec<String> {
    let empty = Ledger::default();
    let ledger = ledger.unwrap_or(&empty);
    let current = |outcome: &&Outcome| tree.is_none_or(|tree| outcome.tree == tree);
    let mut items: Vec<String> = Vec::new();

    for name in due {
        match ledger.bench(name).filter(current) {
            None if ledger.bench_is_running() => items.push(format!("bench runs: {name}")),
            None => items.push(format!("bench due: {name}")),
            Some(outcome) if outcome.state == State::Fail => items.push(outcome.badge()),
            Some(_) => {}
        }
    }

    let other_regressions = ledger
        .benches
        .iter()
        .filter(current)
        .filter(|outcome| outcome.state == State::Fail && !due.contains(&outcome.name))
        .map(Outcome::badge);

    items.extend(other_regressions);

    items
}

#[cfg(test)]
#[path = "bench_trigger_tests.rs"]
mod tests;
