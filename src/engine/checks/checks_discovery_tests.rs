use super::*;

fn repo(name: &str, files: &[(&str, &str)]) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("codehead-checks-discovery-{name}-{}", std::process::id()));

    let _ = std::fs::remove_dir_all(&dir);

    for (path, text) in files {
        let file = dir.join(path);

        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, text).unwrap();
    }

    dir
}

fn commands(found: &[Candidate], kind: Kind) -> Vec<&str> {
    found
        .iter()
        .filter(|candidate| candidate.kind == kind)
        .map(|candidate| candidate.command.as_str())
        .collect()
}

#[test]
fn rust_repo_with_just_check_and_ci() {
    let dir = repo(
        "rust",
        &[
            (
                "justfile",
                "default:\n    @just --list\n\ncheck:\n    cargo test\nx := \"1\"\n",
            ),
            ("Cargo.toml", "[package]\n"),
            ("Cargo.lock", ""),
            (
                ".github/workflows/ci.yml",
                "jobs:\n  a:\n    steps:\n      - run: rustup toolchain install\n      - name: fmt\n        run: cargo fmt --check\n      - run: cargo clippy --all-targets --locked -- -D warnings\n      - run: cargo test --locked\n      - run: cargo build --locked\n",
            ),
        ],
    );

    let found = discover(&dir);
    let config = pick(&found);

    assert_eq!(commands(&found, Kind::Test), ["just check", "cargo test --locked"]);
    assert_eq!(config.lint, "cargo clippy --all-targets --locked -- -D warnings");
    assert_eq!(config.format, "cargo fmt --check");
    assert_eq!(config.types, "");
}

#[test]
fn node_repo_scripts_with_pnpm_and_tsconfig() {
    let dir = repo(
        "node",
        &[
            (
                "package.json",
                r#"{"scripts":{"test":"vitest run","lint":"eslint .","format:check":"prettier --check .","fmt":"prettier -w ."}}"#,
            ),
            ("pnpm-lock.yaml", ""),
            ("tsconfig.json", "{}"),
        ],
    );

    let config = pick(&discover(&dir));

    assert_eq!(config.test, "pnpm run test");
    assert_eq!(config.lint, "pnpm run lint");
    assert_eq!(config.types, "pnpm exec tsc --noEmit");
    assert_eq!(config.format, "pnpm run format:check");
}

#[test]
fn npm_placeholder_test_script_is_skipped() {
    let dir = repo(
        "placeholder",
        &[(
            "package.json",
            r#"{"scripts":{"test":"echo \"Error: no test specified\" && exit 1"}}"#,
        )],
    );

    let found = discover(&dir);

    assert_eq!(commands(&found, Kind::Test), Vec::<&str>::new());
}

#[test]
fn python_repo_with_uv_and_makefile_test() {
    let dir = repo(
        "python",
        &[
            ("Makefile", "test:\n\tpytest\n.PHONY: test\n"),
            (
                "pyproject.toml",
                "[tool.ruff]\n[tool.mypy]\n[tool.pytest.ini_options]\n",
            ),
            ("uv.lock", ""),
        ],
    );

    let config = pick(&discover(&dir));

    assert_eq!(config.test, "make test");
    assert_eq!(config.lint, "uv run ruff check");
    assert_eq!(config.types, "uv run mypy .");
    assert_eq!(config.format, "uv run ruff format --check");
}

#[test]
fn bare_fmt_recipe_never_counts_as_a_check() {
    let dir = repo("fmt", &[("justfile", "fmt:\n    cargo fmt\nlint:\n    cargo clippy\n")]);

    let config = pick(&discover(&dir));

    assert_eq!(config.format, "");
    assert_eq!(config.lint, "just lint");
}

#[test]
fn ci_commands_are_whole_words_that_run_outside_ci() {
    let dir = repo(
        "ci",
        &[
            (
                ".github/workflows/ci.yml",
                "steps:\n  - run: echo latest\n  - run: pytest ${{ matrix.args }}\n  - run: pytest -q\n",
            ),
            (
                ".gitlab-ci.yml",
                "stages:\n  - test\nunit:\n  script:\n    - go test ./...\n  only:\n    - test branches\n",
            ),
        ],
    );

    assert_eq!(commands(&discover(&dir), Kind::Test), ["pytest -q", "go test ./..."]);
}
