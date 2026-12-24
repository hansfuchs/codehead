use super::*;

fn dir(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("codehead-bench-discovery-{name}-{}", std::process::id()));

    let _ = std::fs::remove_dir_all(&dir);

    std::fs::create_dir_all(&dir).unwrap();

    dir
}

pub(crate) fn git(dir: &Path, args: &[&str]) {
    let status = std::process::Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .unwrap();

    assert!(status.success(), "git {args:?}");
}

#[test]
fn hyperfine_lines_of_a_justfile_become_benches() {
    let dir = dir("just");

    std::fs::write(dir.join("Cargo.toml"), "[package]\nname = \"x\"\n").unwrap();
    std::fs::write(
        dir.join("justfile"),
        "perf: build\n    hyperfine --warmup 3 -n big 'target/release/x parse big.json' \"target/release/x parse small.json\"\n\nbench:\n    cargo bench\n",
    )
    .unwrap();

    let found = discover(&dir);

    let names: Vec<&str> = found.iter().map(|candidate| candidate.name.as_str()).collect();

    assert_eq!(names, ["perf_1", "perf_2", "bench"]);
    assert_eq!(found[0].bench.cmd, "target/release/x parse big.json");
    assert_eq!(found[0].bench.paths, ["src/**", "Cargo.toml", "Cargo.lock"]);
    assert_eq!(found[2].bench.cmd, "just bench");
    assert_eq!(found[2].source, "justfile");
}

#[test]
fn criterion_go_and_pytest_benchmark() {
    let rust = dir("criterion");

    std::fs::write(rust.join("Cargo.toml"), "[dev-dependencies]\ncriterion = \"0.5\"\n").unwrap();
    std::fs::write(rust.join("Cargo.lock"), "").unwrap();

    let go = dir("go");

    std::fs::write(go.join("go.mod"), "module x\n").unwrap();
    std::fs::write(
        go.join("x_test.go"),
        "package x\nfunc BenchmarkParse(b *testing.B) {}\n",
    )
    .unwrap();
    git(&go, &["init", "-q"]);
    git(&go, &["add", "-A"]);

    let python = dir("python");

    std::fs::write(python.join("pyproject.toml"), "[dev]\ndeps = [\"pytest-benchmark\"]\n").unwrap();
    std::fs::write(python.join("uv.lock"), "").unwrap();

    let rust_found = discover(&rust);
    let go_found = discover(&go);
    let python_found = discover(&python);

    assert_eq!(rust_found[0].bench.cmd, "cargo bench --locked");
    assert_eq!(rust_found[0].bench.build, "cargo bench --no-run --locked");
    assert_eq!(go_found[0].name, "go_bench");
    assert_eq!(python_found[0].bench.cmd, "uv run pytest --benchmark-only -q");
}

#[test]
fn vitest_bench_scripts_and_k6_files() {
    let dir = dir("node");

    std::fs::write(
        dir.join("package.json"),
        r#"{"scripts": {"build": "tsc", "perf": "vitest bench --run"}, "devDependencies": {"vitest": "3"}}"#,
    )
    .unwrap();
    std::fs::write(dir.join("pnpm-lock.yaml"), "").unwrap();
    std::fs::create_dir_all(dir.join("load")).unwrap();
    std::fs::write(dir.join("load/api.js"), "import http from 'k6/http';\n").unwrap();
    git(&dir, &["init", "-q"]);
    git(&dir, &["add", "-A"]);

    let found = discover(&dir);

    assert_eq!(found[0].bench.cmd, "pnpm run perf");
    assert_eq!(found[0].bench.build, "pnpm run build");
    assert_eq!(found[1].name, "k6_api");
    assert_eq!(found[1].bench.cmd, "k6 run --quiet load/api.js");
    assert!(found[1].note.contains("server"));
}

#[test]
fn hyperfine_options_with_values_are_not_commands() {
    let commands = hyperfine_commands("hyperfine -w 2 --export-json=out.json -p 'make clean' 'sleep 0.1' sleep");

    assert_eq!(commands, ["sleep 0.1", "sleep"]);
}

#[test]
fn a_repo_without_benches_has_0_candidates() {
    let dir = dir("none");

    std::fs::write(dir.join("justfile"), "test:\n    cargo test\n").unwrap();

    assert_eq!(discover(&dir).len(), 0);
}

#[test]
fn a_perf_recipe_without_hyperfine_lines_is_a_bench() {
    let dir = dir("perf-recipe");

    std::fs::write(
        dir.join("justfile"),
        "perf *filter:\n    cargo test --release perf -- --ignored\n",
    )
    .unwrap();

    let found = discover(&dir);

    assert_eq!(found[0].name, "perf");
    assert_eq!(found[0].bench.cmd, "just perf");
}

#[test]
fn a_planted_link_or_fifo_is_no_bench_source() {
    let dir = crate::infra::fixture::temp_dir("bench-planted");

    std::fs::create_dir_all(dir.join(".codehead")).unwrap();
    std::fs::write(dir.join("secret"), "KEY=secret").unwrap();
    std::os::unix::fs::symlink(dir.join("secret"), dir.join(".codehead/bench.toml")).unwrap();
    crate::infra::fixture::sh(&dir, "mkfifo justfile package.json Cargo.toml");

    assert!(crate::engine::bench::config::load(&dir).is_none());
    assert_eq!(discover(&dir).len(), 0);

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_recipe_line_goes_on_after_a_backslash() {
    let found = recipes(
        "perf:\n    @hyperfine --sort command \\\n        --output null \\\n        'x parse'\n    echo done\n",
    );

    assert_eq!(found[0].1.len(), 2, "{found:?}");
    assert_eq!(hyperfine_commands(&found[0].1[0]), ["x parse"]);
}
