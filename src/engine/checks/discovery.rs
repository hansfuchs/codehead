//! Candidate check commands of a repo, 0 config: what its task runner, its package scripts, its
//! CI and its language defaults say. Order = preference: the repo's own words first.

use std::path::Path;

use super::{Config, Kind};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Candidate {
    pub kind: Kind,
    pub command: String,
    /// Where it comes from: `justfile`, `package.json`, `.github/workflows/ci.yml`, `Cargo.toml`.
    pub source: String,
}

/// Recipe / target names per kind. Only names that check: a bare `fmt` writes files.
const RECIPES: [(Kind, &[&str]); 4] = [
    (Kind::Test, &["test", "tests"]),
    (Kind::Lint, &["lint", "clippy"]),
    (Kind::Types, &["typecheck", "types", "check-types", "tsc"]),
    (
        Kind::Format,
        &["fmt-check", "format-check", "check-fmt", "check-format", "lint-fmt"],
    ),
];

/// package.json script names per kind.
const SCRIPTS: [(Kind, &[&str]); 4] = [
    (Kind::Test, &["test"]),
    (Kind::Lint, &["lint"]),
    (Kind::Types, &["typecheck", "type-check", "types", "check-types", "tsc"]),
    (
        Kind::Format,
        &[
            "format:check",
            "fmt:check",
            "prettier:check",
            "check-format",
            "check:format",
        ],
    ),
];

/// Words in a CI command per kind (checked in this order: `cargo fmt --check` is format).
const CI_WORDS: [(Kind, &[&str]); 4] = [
    (
        Kind::Format,
        &[
            "fmt --check",
            "fmt -- --check",
            "prettier --check",
            "format --check",
            "black --check",
            "gofmt",
        ],
    ),
    (Kind::Types, &["tsc", "mypy", "pyright", "typecheck"]),
    (Kind::Lint, &["clippy", "lint", "ruff check", "go vet", "eslint"]),
    (Kind::Test, &["test", "pytest", "jest", "vitest"]),
];

/// Every candidate in DIR, preferred first.
pub(crate) fn discover(dir: &Path) -> Vec<Candidate> {
    let mut found = Vec::new();

    runner_recipes(dir, &mut found);
    package_scripts(dir, &mut found);
    ci_commands(dir, &mut found);
    cargo_defaults(dir, &mut found);
    python_defaults(dir, &mut found);
    go_defaults(dir, &mut found);

    let mut seen = std::collections::HashSet::new();

    found.retain(|candidate| seen.insert((candidate.kind, candidate.command.clone())));

    found
}

/// The first candidate per kind: the proposal the lead confirms or edits.
pub(crate) fn pick(candidates: &[Candidate]) -> Config {
    let mut config = Config::default();

    for kind in Kind::COMMANDS {
        if let Some(first) = candidates.iter().find(|candidate| candidate.kind == kind) {
            config.set(kind, &first.command);
        }
    }

    config
}

fn push(found: &mut Vec<Candidate>, kind: Kind, command: impl Into<String>, source: &str) {
    found.push(Candidate {
        kind,
        command: command.into(),
        source: source.to_string(),
    });
}

/// justfile recipes and Makefile targets. A `check` recipe with 0 test recipe: a test
/// candidate (codehead's own `just check` runs fmt, clippy and the tests).
fn runner_recipes(dir: &Path, found: &mut Vec<Candidate>) {
    let runners = [
        ("just", ["justfile", "Justfile", ".justfile"]),
        ("make", ["Makefile", "makefile", "GNUmakefile"]),
    ];

    for (program, files) in runners {
        let Some((file, text)) = files
            .iter()
            .find_map(|name| crate::infra::agent_files::read_text(dir, name).map(|text| (*name, text)))
        else {
            continue;
        };

        recipe_candidates(program, file, &recipe_names(&text), found);
    }
}

fn recipe_candidates(program: &str, file: &str, names: &[String], found: &mut Vec<Candidate>) {
    for (kind, wanted) in RECIPES {
        if let Some(name) = wanted.iter().find(|name| names.iter().any(|have| have == *name)) {
            push(found, kind, format!("{program} {name}"), file);
        }
    }

    if names.iter().any(|name| name == "check") && !found.iter().any(|candidate| candidate.kind == Kind::Test) {
        push(found, Kind::Test, format!("{program} check"), file);
    }
}

/// Names of recipes / targets: a line that starts at column 0 with `name …:` (not `:=`).
fn recipe_names(text: &str) -> Vec<String> {
    text.lines()
        .filter(|line| !line.starts_with([' ', '\t', '#', '.', '@']))
        .filter_map(|line| line.split_once(':'))
        .filter(|(_, rest)| !rest.starts_with('='))
        .filter_map(|(head, _)| head.split_whitespace().next())
        .filter(|name| {
            name.chars()
                .all(|letter| letter.is_alphanumeric() || letter == '-' || letter == '_')
        })
        .map(String::from)
        .collect()
}

fn package_scripts(dir: &Path, found: &mut Vec<Candidate>) {
    let Some(package) = crate::infra::agent_files::read_text(dir, "package.json")
        .and_then(|text| serde_json::from_str::<serde_json::Value>(&text).ok())
    else {
        return;
    };

    let manager = node_manager(dir);
    let scripts = package["scripts"].as_object().cloned().unwrap_or_default();

    for (kind, wanted) in SCRIPTS {
        let Some(name) = wanted.iter().find(|name| {
            scripts
                .get(**name)
                .and_then(serde_json::Value::as_str)
                .is_some_and(|body| !body.contains("no test specified"))
        }) else {
            continue;
        };

        push(found, kind, format!("{manager} run {name}"), "package.json");
    }

    if dir.join("tsconfig.json").is_file() {
        let exec = node_exec(manager);

        push(found, Kind::Types, format!("{exec} tsc --noEmit"), "tsconfig.json");
    }
}

/// The Node package manager of DIR, by its lockfile (npm without one).
pub(crate) fn node_manager(dir: &Path) -> &'static str {
    [
        ("bun.lock", "bun"),
        ("bun.lockb", "bun"),
        ("pnpm-lock.yaml", "pnpm"),
        ("yarn.lock", "yarn"),
    ]
    .into_iter()
    .find(|(lockfile, _)| dir.join(lockfile).is_file())
    .map_or("npm", |(_, manager)| manager)
}

/// How MANAGER runs a package's binary.
pub(crate) fn node_exec(manager: &str) -> &'static str {
    match manager {
        "pnpm" => "pnpm exec",
        "yarn" => "yarn",
        "bun" => "bunx",
        _ => "npx",
    }
}

/// Single-line `run:` commands of GitHub workflows and `- cmd` lines of `.gitlab-ci.yml`.
fn ci_commands(dir: &Path, found: &mut Vec<Candidate>) {
    let mut files: Vec<std::path::PathBuf> = std::fs::read_dir(dir.join(".github/workflows"))
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| {
            path.extension()
                .is_some_and(|extension| extension == "yml" || extension == "yaml")
        })
        .collect();

    files.sort();
    files.push(dir.join(".gitlab-ci.yml"));

    for file in files {
        let rel = file.strip_prefix(dir).unwrap_or(&file).to_string_lossy();

        let Some(text) = crate::infra::agent_files::read_text(dir, &rel) else {
            continue;
        };

        let source = file.strip_prefix(dir).unwrap_or(&file).display().to_string();

        let commands = text.lines().filter_map(ci_command);

        found.extend(commands.filter_map(|command| {
            ci_kind(command).map(|kind| Candidate {
                kind,
                command: command.to_string(),
                source: source.clone(),
            })
        }));
    }
}

fn ci_command(line: &str) -> Option<&str> {
    let line = line.trim_start().trim_start_matches("- ").trim_start();
    let command = line.strip_prefix("run:").map_or(line, str::trim);

    let plain = !command.is_empty()
        && !command.starts_with(['|', '>', '$', '#', '"', '\''])
        && !command.contains(": ")
        && !command.ends_with(':');

    (plain && line.starts_with("run:")).then_some(command)
}

fn ci_kind(command: &str) -> Option<Kind> {
    if command.contains("install") || command.contains("build") && !command.contains("test") {
        return None;
    }

    CI_WORDS
        .into_iter()
        .find(|(_, words)| words.iter().any(|word| command.contains(word)))
        .map(|(kind, _)| kind)
}

fn cargo_defaults(dir: &Path, found: &mut Vec<Candidate>) {
    if !dir.join("Cargo.toml").is_file() {
        return;
    }

    let locked = if dir.join("Cargo.lock").is_file() {
        " --locked"
    } else {
        ""
    };

    push(found, Kind::Test, format!("cargo test{locked}"), "Cargo.toml");
    push(
        found,
        Kind::Lint,
        format!("cargo clippy --all-targets{locked} -- -D warnings"),
        "Cargo.toml",
    );
    push(found, Kind::Format, "cargo fmt --check", "Cargo.toml");
}

fn python_defaults(dir: &Path, found: &mut Vec<Candidate>) {
    let Some(text) = crate::infra::agent_files::read_text(dir, "pyproject.toml") else {
        return;
    };

    let run = if dir.join("uv.lock").is_file() {
        "uv run "
    } else if dir.join("poetry.lock").is_file() {
        "poetry run "
    } else {
        ""
    };

    let tools = [
        (Kind::Test, "pytest", "pytest -q"),
        (Kind::Lint, "ruff", "ruff check"),
        (Kind::Format, "ruff", "ruff format --check"),
        (Kind::Format, "black", "black --check ."),
        (Kind::Types, "mypy", "mypy ."),
        (Kind::Types, "pyright", "pyright"),
    ];

    for (kind, tool, command) in tools {
        if text.contains(tool) {
            push(found, kind, format!("{run}{command}"), "pyproject.toml");
        }
    }
}

fn go_defaults(dir: &Path, found: &mut Vec<Candidate>) {
    if !dir.join("go.mod").is_file() {
        return;
    }

    push(found, Kind::Test, "go test ./...", "go.mod");
    push(found, Kind::Lint, "go vet ./...", "go.mod");
    push(found, Kind::Format, r#"test -z "$(gofmt -l .)""#, "go.mod");
}

#[cfg(test)]
#[path = "checks_discovery_tests.rs"]
mod tests;
