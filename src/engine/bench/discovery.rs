//! Candidate benches of a repo without config, in order of preference: the repo's own words first.

use std::path::Path;

use super::config::slug;
use super::discovery_node::{k6_scripts, node_bench};
use super::{Bench, Metric};
use crate::infra::agent_files;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Candidate {
    pub name: String,
    pub bench: Bench,
    /// Where it comes from: `justfile`, `Cargo.toml`, `bench/load.js`.
    pub source: String,
    /// What the lead must check before it confirms (an HTTP bench needs the server per side).
    pub note: String,
}

/// Recipe / target names that run the repo's benches.
const BENCH_RECIPES: [&str; 4] = ["bench", "benchmark", "benches", "perf"];

/// Runs per side for a whole framework run (it repeats inside: minutes per run).
const FRAMEWORK_RUNS: u32 = 3;

/// Every candidate in DIR, preferred first, 1 per name.
pub(crate) fn discover(dir: &Path) -> Vec<Candidate> {
    let files = tracked(dir);
    let paths = default_paths(dir);
    let mut found = Vec::new();

    runner_lines(dir, &paths, &mut found);
    cargo_bench(dir, &mut found);
    go_bench(&files, dir, &mut found);
    python_bench(dir, &mut found);
    node_bench(dir, &files, &paths, &mut found);
    k6_scripts(dir, &files, &mut found);

    let mut names = std::collections::HashSet::new();
    let mut commands = std::collections::HashSet::new();

    found.retain(|candidate| names.insert(candidate.name.clone()) && commands.insert(candidate.bench.cmd.clone()));

    found
}

pub(super) fn candidate(name: &str, bench: Bench, source: &str, note: &str) -> Candidate {
    Candidate {
        name: slug(name),
        bench,
        source: source.to_string(),
        note: note.to_string(),
    }
}

/// The files git tracks in DIR (0 git: none).
fn tracked(dir: &Path) -> Vec<String> {
    crate::infra::git::stdout(dir, &["ls-files", "-z"])
        .unwrap_or_default()
        .split('\0')
        .filter(|path| !path.is_empty())
        .map(String::from)
        .collect()
}

/// The source globs of DIR's language: what a bench of it depends on.
fn default_paths(dir: &Path) -> Vec<String> {
    let globs: &[&str] = if dir.join("Cargo.toml").is_file() {
        &["src/**", "Cargo.toml", "Cargo.lock"]
    } else if dir.join("go.mod").is_file() {
        &["*.go", "go.mod", "go.sum"]
    } else if dir.join("pyproject.toml").is_file() {
        &["*.py", "pyproject.toml"]
    } else if dir.join("package.json").is_file() {
        &["src/**", "package.json"]
    } else {
        &[]
    };

    globs.iter().map(|glob| (*glob).to_string()).collect()
}

/// Recipes of a justfile / Makefile: name and body lines (indented lines under a `name …:`).
pub(crate) fn recipes(text: &str) -> Vec<(String, Vec<String>)> {
    let mut found: Vec<(String, Vec<String>)> = Vec::new();

    for line in text.lines() {
        let indented = line.starts_with([' ', '\t']);

        if let (true, Some((_, body))) = (indented, found.last_mut()) {
            push_line(body, line.trim());
        }

        if indented {
            continue;
        }

        let header = line
            .split_once(':')
            .filter(|(_, rest)| !rest.starts_with('='))
            .and_then(|(head, _)| head.split_whitespace().next())
            .filter(|name| {
                name.chars()
                    .all(|letter| letter.is_alphanumeric() || "-_".contains(letter))
            });

        if let Some(name) = header.filter(|_| !line.starts_with(['#', '.', '@'])) {
            found.push((name.to_string(), Vec::new()));
        }
    }

    found
}

/// `hyperfine` and `oha` lines, `bench` recipes of the justfile / Makefile.
fn runner_lines(dir: &Path, paths: &[String], found: &mut Vec<Candidate>) {
    let runners = [
        ("just", ["justfile", "Justfile", ".justfile"]),
        ("make", ["Makefile", "makefile", "GNUmakefile"]),
    ];

    for (program, names) in runners {
        let Some((file, text)) = names
            .iter()
            .find_map(|name| agent_files::read_text(dir, name).map(|text| (*name, text)))
        else {
            continue;
        };

        for (recipe, body) in recipes(&text) {
            recipe_candidates(program, file, &recipe, &body, paths, found);
        }
    }
}

fn recipe_candidates(
    program: &str,
    file: &str,
    recipe: &str,
    body: &[String],
    paths: &[String],
    found: &mut Vec<Candidate>,
) {
    let plain = |cmd: String| Bench {
        cmd,
        paths: paths.to_vec(),
        ..Bench::default()
    };

    for line in body {
        if line.starts_with("hyperfine") {
            found.extend(hyperfine_candidates(recipe, file, line, paths));
        } else if line.starts_with("oha ") {
            let note = "HTTP: the server of each checkout must run, on its own port";

            found.push(candidate(&format!("{recipe}_http"), plain(line.clone()), file, note));
        }
    }

    // a recipe whose hyperfine / oha lines became benches: 0 bench for the whole recipe
    let measured = body
        .iter()
        .any(|line| line.starts_with("hyperfine") || line.starts_with("oha "));

    if BENCH_RECIPES.contains(&recipe) && !measured {
        let bench = Bench {
            runs: FRAMEWORK_RUNS,
            ..plain(format!("{program} {recipe}"))
        };

        found.push(candidate(recipe, bench, file, ""));
    }
}

/// 1 candidate per command of hyperfine LINE in RECIPE: `perf`, or `perf_1`, `perf_2`.
fn hyperfine_candidates(recipe: &str, file: &str, line: &str, paths: &[String]) -> Vec<Candidate> {
    let commands = hyperfine_commands(line);
    let several = commands.len() > 1;

    commands
        .into_iter()
        .enumerate()
        .map(|(i, cmd)| {
            let name = if several {
                format!("{recipe}_{}", i + 1)
            } else {
                recipe.to_string()
            };

            let bench = Bench {
                cmd,
                paths: paths.to_vec(),
                ..Bench::default()
            };

            candidate(&name, bench, file, "")
        })
        .collect()
}

/// The commands of 1 `hyperfine` LINE: its quoted args that are not an option's value.
pub(crate) fn hyperfine_commands(line: &str) -> Vec<String> {
    let mut commands = Vec::new();
    let mut words = shell_words(line).into_iter().skip(1);

    while let Some(word) = words.next() {
        // the options that take a value: skip it
        if word.starts_with('-') && !word.contains('=') && needs_argument(&word) {
            words.next();
            continue;
        }

        if word.starts_with('-') {
            continue;
        }

        commands.push(word);
    }

    commands
}

fn needs_argument(option: &str) -> bool {
    [
        "-w",
        "--warmup",
        "-r",
        "--runs",
        "-m",
        "--min-runs",
        "-M",
        "--max-runs",
        "-p",
        "--prepare",
        "-c",
        "--cleanup",
        "-P",
        "--parameter-scan",
        "-L",
        "--parameter-list",
        "-S",
        "--shell",
        "-n",
        "--command-name",
        "--export-json",
        "--export-markdown",
        "--export-csv",
        "--style",
        "-u",
        "--time-unit",
        "-D",
        "--parameter-step-size",
        "--setup",
        "-s",
        "--conclude",
        "-C",
        "--sort",
        "--input",
        "--output",
        "--reference",
        "--reference-name",
        "-N",
    ]
    .contains(&option)
}

/// Recipe LINE onto BODY: joined to the line before it when that ends with `\`.
fn push_line(body: &mut Vec<String>, line: &str) {
    if let Some(open) = body.last_mut().filter(|last| last.ends_with('\\')) {
        open.pop();
        open.push_str(line);
        return;
    }

    body.push(line.trim_start_matches('@').trim().to_string());
}

/// LINE split like `sh` does for plain words and '…' / "…" quotes (0 escapes, 0 expansion).
fn shell_words(line: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut word = String::new();
    let mut quote: Option<char> = None;
    let mut open = false;

    for letter in line.chars() {
        match (quote, letter) {
            (Some(open_quote), _) if letter == open_quote => quote = None,
            (Some(_), _) => word.push(letter),
            (None, '\'' | '"') => (quote, open) = (Some(letter), true),
            (None, ' ' | '\t') if open => {
                words.push(std::mem::take(&mut word));
                open = false;
            }
            (None, ' ' | '\t') => {}
            (None, _) => {
                word.push(letter);
                open = true;
            }
        }
    }

    if open {
        words.push(word);
    }

    words
}

fn cargo_bench(dir: &Path, found: &mut Vec<Candidate>) {
    let Some(text) = agent_files::read_text(dir, "Cargo.toml") else {
        return;
    };
    if !(text.contains("[[bench]]") || text.contains("criterion") || dir.join("benches").is_dir()) {
        return;
    }

    let locked = if dir.join("Cargo.lock").is_file() {
        " --locked"
    } else {
        ""
    };

    let bench = Bench {
        cmd: format!("cargo bench{locked}"),
        build: format!("cargo bench --no-run{locked}"),
        paths: vec![
            "src/**".into(),
            "benches/**".into(),
            "Cargo.toml".into(),
            "Cargo.lock".into(),
        ],
        metric: Metric::Time,
        runs: FRAMEWORK_RUNS,
    };

    found.push(candidate("cargo_bench", bench, "Cargo.toml", ""));
}

fn go_bench(files: &[String], dir: &Path, found: &mut Vec<Candidate>) {
    let has_bench = files
        .iter()
        .filter(|path| path.ends_with("_test.go"))
        .any(|path| agent_files::read_text(dir, path).is_some_and(|text| text.contains("func Benchmark")));
    if !has_bench {
        return;
    }

    let bench = Bench {
        cmd: "go test -run '^$' -bench . ./...".into(),
        build: "go test -run '^$' -bench '^$' ./...".into(),
        paths: vec!["*.go".into(), "go.mod".into(), "go.sum".into()],
        metric: Metric::Time,
        runs: FRAMEWORK_RUNS,
    };

    found.push(candidate("go_bench", bench, "_test.go: func Benchmark", ""));
}

fn python_bench(dir: &Path, found: &mut Vec<Candidate>) {
    let manifests = [
        "pyproject.toml",
        "requirements-dev.txt",
        "requirements.txt",
        "setup.cfg",
    ];
    let Some(source) = manifests
        .into_iter()
        .find(|name| agent_files::read_text(dir, name).is_some_and(|text| text.contains("pytest-benchmark")))
    else {
        return;
    };

    let run = if dir.join("uv.lock").is_file() {
        "uv run "
    } else if dir.join("poetry.lock").is_file() {
        "poetry run "
    } else {
        ""
    };

    let bench = Bench {
        cmd: format!("{run}pytest --benchmark-only -q"),
        paths: vec!["*.py".into(), "pyproject.toml".into()],
        runs: FRAMEWORK_RUNS,
        ..Bench::default()
    };

    found.push(candidate("pytest_benchmark", bench, source, ""));
}

#[cfg(test)]
#[path = "bench_discovery_tests.rs"]
pub(crate) mod tests;
