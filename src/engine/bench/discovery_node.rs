//! Bench candidates of a JS / TS repo: vitest / tinybench `bench`, a `bench` script, k6 scripts.

use std::path::Path;

use serde_json::Value;

use super::discovery::{Candidate, candidate};
use super::{Bench, Metric};

/// Runs per side for a whole framework run.
const FRAMEWORK_RUNS: u32 = 3;

/// package.json: a script that runs `vitest bench` or is named `bench`; else vitest + a
/// `*.bench.*` file → `vitest bench --run`.
pub(super) fn node_bench(dir: &Path, files: &[String], paths: &[String], found: &mut Vec<Candidate>) {
    let Some(package) = std::fs::read_to_string(dir.join("package.json"))
        .ok()
        .and_then(|text| serde_json::from_str::<Value>(&text).ok())
    else {
        return;
    };

    let manager = manager(dir);
    let scripts = package["scripts"].as_object().cloned().unwrap_or_default();

    let script = |name: &str| {
        scripts
            .get(name)
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string()
    };

    let build = if scripts.contains_key("build") {
        format!("{manager} run build")
    } else {
        String::new()
    };

    let named = scripts.iter().find_map(|(name, body)| {
        let body = body.as_str().unwrap_or_default();

        (body.contains("vitest bench") || body.contains("tinybench") || ["bench", "benchmark"].contains(&name.as_str()))
            .then(|| name.clone())
    });

    let depends = |dependency: &str| {
        ["dependencies", "devDependencies"]
            .iter()
            .any(|key| package[*key].get(dependency).is_some())
    };

    let bench_file = files.iter().any(|path| path.contains(".bench."));

    let cmd = match named {
        Some(name) if !script(&name).is_empty() => format!("{manager} run {name}"),
        _ if depends("vitest") && bench_file => format!("{} vitest bench --run", exec(manager)),
        _ => return,
    };

    let bench = Bench {
        cmd,
        build,
        paths: paths.to_vec(),
        metric: Metric::Time,
        runs: FRAMEWORK_RUNS,
    };

    found.push(candidate("node_bench", bench, "package.json", ""));
}

fn manager(dir: &Path) -> &'static str {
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

fn exec(manager: &str) -> &'static str {
    match manager {
        "pnpm" => "pnpm exec",
        "yarn" => "yarn",
        "bun" => "bunx",
        _ => "npx",
    }
}

/// Tracked `.js` / `.ts` files that import k6: `k6 run --quiet <file>`.
pub(super) fn k6_scripts(dir: &Path, files: &[String], found: &mut Vec<Candidate>) {
    let scripts = files
        .iter()
        .filter(|path| {
            Path::new(path)
                .extension()
                .is_some_and(|extension| extension.eq_ignore_ascii_case("js") || extension.eq_ignore_ascii_case("ts"))
        })
        .filter(|path| {
            std::fs::read_to_string(dir.join(path))
                .is_ok_and(|text| text.contains("from 'k6") || text.contains("from \"k6"))
        });

    for path in scripts.take(5) {
        let stem = path.rsplit('/').next().unwrap_or(path);
        let stem = stem.split('.').next().unwrap_or(stem);
        let bench = Bench {
            cmd: format!("k6 run --quiet {path}"),
            runs: FRAMEWORK_RUNS,
            ..Bench::default()
        };

        let note = "HTTP: the server of each checkout must run, on its own port";

        found.push(candidate(&format!("k6_{stem}"), bench, path, note));
    }
}
