//! codehead's own scanners: gitleaks and osv-scanner on what the branch adds. A missing tool = a skip with a hint.

use std::collections::{BTreeMap, BTreeSet};
use std::hash::{Hash, Hasher};
use std::path::Path;
use std::time::Duration;

use super::{Kind, Marker, Run, State, run};

const LOCKFILES: [&str; 12] = [
    "Cargo.lock",
    "package-lock.json",
    "pnpm-lock.yaml",
    "yarn.lock",
    "bun.lock",
    "poetry.lock",
    "uv.lock",
    "Pipfile.lock",
    "go.sum",
    "Gemfile.lock",
    "composer.lock",
    "requirements.txt",
];

const SCAN_TIMEOUT: Duration = Duration::from_secs(300);

/// Added lines per path: (line number, text).
pub(crate) type Added = BTreeMap<String, Vec<(u32, String)>>;

/// Lines the branch adds against BASE, untracked files whole. Err: git failed, so nothing is known.
pub(crate) fn added_lines(dir: &Path, base: &str) -> Result<Added, String> {
    let git = |args: &[&str]| crate::infra::git::run(dir, args, None, None);
    let mut args = vec!["-c", "core.quotePath=false", "diff", "-U0", "--no-renames"];

    args.extend(crate::infra::git::OWN_DIFF);
    args.extend([base, "--"]);

    let mut added = parse_added(&git(&args)?);
    let untracked = git(&["ls-files", "--others", "--exclude-standard", "-z"])?;

    // regular files only, 0 symlinked parent: a link to a key outside reads 0 of it
    for path in untracked.split('\0').filter(|path| !path.is_empty()) {
        let Some(text) =
            crate::infra::agent_files::read_head(dir, path).and_then(|bytes| String::from_utf8(bytes).ok())
        else {
            continue;
        };

        let lines = text.lines().zip(1..).map(|(line, number)| (number, line.to_string()));

        added.insert(path.to_string(), lines.collect());
    }

    Ok(added)
}

/// `+` lines of a `-U0` DIFF with their new line numbers.
pub(crate) fn parse_added(diff: &str) -> Added {
    let mut added = Added::new();
    let mut path: Option<String> = None;
    let mut next = 0u32;

    // only outside a hunk is `+++ b/x` a file name; in a hunk it is an added line `++ b/x` (the agent's text)
    let mut header = false;

    for line in diff.lines() {
        if line.starts_with("diff --git ") {
            header = true;
        } else if let Some(name) = line.strip_prefix("+++ ").filter(|_| header) {
            path = crate::infra::git::header_path(name);
        } else if let Some(hunk) = line.strip_prefix("@@ ") {
            header = false;
            next = hunk_start(hunk);
        } else if let (Some(text), Some(name), false) = (line.strip_prefix('+'), &path, header) {
            added.entry(name.clone()).or_default().push((next, text.to_string()));
            next += 1;
        }
    }

    added
}

/// `-a,b +c,d @@` → c.
fn hunk_start(hunk: &str) -> u32 {
    hunk.split_whitespace()
        .find_map(|part| part.strip_prefix('+'))
        .and_then(|range| range.split(',').next())
        .and_then(|start| start.parse().ok())
        .unwrap_or(1)
}

/// The scan's own rules. A `.gitleaks.toml` of the branch never chooses what is found in the branch.
const GITLEAKS_CONFIG: &str = "[extend]\nuseDefault = true\n";

/// Files gitleaks reads its rules from when they are in the scanned folder.
const GITLEAKS_FILES: [&str; 2] = [".gitleaks.toml", ".gitleaksignore"];

/// gitleaks over ADDED lines only, at their line numbers: a secret the base already had is not the branch's.
pub(crate) fn secrets(added: &Result<Added, String>) -> Run {
    let added = match added {
        Ok(added) => added,
        Err(error) => return Run::skipped(Kind::Secrets, error.clone()),
    };

    if !crate::infra::paths::on_path("gitleaks") {
        return Run::skipped(Kind::Secrets, "gitleaks not installed");
    }

    let scratch = match crate::infra::paths::Scratch::new("gitleaks") {
        Ok(scratch) => scratch,
        Err(error) => return Run::skipped(Kind::Secrets, error.to_string()),
    };

    write_tree(&scratch, added);

    let report = scratch.join("report.json");
    let mut command = run::low_priority(&scratch, "gitleaks");

    command
        .args([
            "dir",
            "tree",
            "--no-banner",
            "--redact",
            "--ignore-gitleaks-allow",
            "--config",
            "rules.toml",
            "--exit-code",
            "0",
            "--report-format",
            "json",
            "--report-path",
        ])
        .arg(&report);

    let output = run::collect_command(command, "gitleaks", SCAN_TIMEOUT);

    // the scan ran sandboxed with the scratch dir writable: a regular file only
    let findings = crate::infra::agent_files::read_text(&scratch, "report.json").unwrap_or_default();

    match output {
        Ok(output) if output.exit == Some(0) => secrets_run(&findings, output.seconds),
        Ok(output) => failed_tool(Kind::Secrets, "gitleaks", &output),
        Err(error) => Run::skipped(Kind::Secrets, error),
    }
}

/// The scan's rules and ADDED as files below `tree` of SCRATCH.
fn write_tree(scratch: &Path, added: &Added) {
    // a path git named, relative and below the tree only: never a write outside the scratch dir
    let plain = |path: &str| {
        Path::new(path)
            .components()
            .all(|part| matches!(part, std::path::Component::Normal(_)))
    };

    // host file: a new scratch dir of codehead, before the scan runs
    let _ = std::fs::write(scratch.join("rules.toml"), GITLEAKS_CONFIG);

    for (path, lines) in added
        .iter()
        .filter(|(path, _)| plain(path) && !GITLEAKS_FILES.contains(&path.as_str()))
    {
        write_sparse(&scratch.join("tree").join(path), lines);
    }
}

fn secrets_run(report: &str, seconds: f64) -> Run {
    let Ok(findings) = serde_json::from_str::<Vec<serde_json::Value>>(report) else {
        return Run::skipped(Kind::Secrets, "gitleaks: its report cannot be read");
    };

    let markers: Vec<Marker> = findings
        .iter()
        .map(|finding| Marker {
            path: finding["File"]
                .as_str()
                .unwrap_or_default()
                .trim_start_matches("tree/")
                .to_string(),
            line: finding["StartLine"].as_u64().unwrap_or_default() as u32,
            text: format!(
                "secret: {}",
                finding["Description"]
                    .as_str()
                    .or(finding["RuleID"].as_str())
                    .unwrap_or("finding")
            ),
        })
        .collect();

    Run {
        kind: Kind::Secrets,
        command: "gitleaks dir (added lines)".into(),
        state: if markers.is_empty() { State::Pass } else { State::Fail },
        failed: Some(markers.len() as u64),
        seconds,
        markers,
        ..Run::default()
    }
}

/// PATH with LINES at their numbers, blank lines between.
fn write_sparse(path: &Path, lines: &[(u32, String)]) {
    let mut text = String::new();
    let mut at = 1;

    for (number, line) in lines {
        while at < *number {
            text.push('\n');
            at += 1;
        }

        text.push_str(line);
        text.push('\n');
        at += 1;
    }

    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }

    // host file: a new scratch dir of codehead, before the scan runs
    let _ = std::fs::write(path, text);
}

/// The lockfiles among CHANGED.
pub(crate) fn changed_lockfiles(changed: &[String]) -> Vec<String> {
    changed
        .iter()
        .filter(|path| {
            let name = path.rsplit('/').next().unwrap_or(path);

            LOCKFILES.contains(&name)
        })
        .cloned()
        .collect()
}

/// The hash of LOCKFILES' contents in DIR: a deps result with the same key is reused.
pub(crate) fn lockfiles_key(dir: &Path, lockfiles: &[String]) -> String {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();

    for path in lockfiles {
        path.hash(&mut hasher);

        // the agent names and shapes the file: a link or a FIFO never reads
        crate::infra::agent_files::read_head(dir, path)
            .unwrap_or_default()
            .hash(&mut hasher);
    }

    format!("{:016x}", hasher.finish())
}

/// osv-scanner on each of LOCKFILES, branch and base: only vulnerabilities the base lacks count.
pub(crate) fn deps(dir: &Path, base: &str, lockfiles: &[String]) -> Run {
    if lockfiles.is_empty() {
        return Run::skipped(Kind::Deps, "0 lockfile changed");
    }

    if !crate::infra::paths::on_path("osv-scanner") {
        return Run::skipped(Kind::Deps, "osv-scanner not installed");
    }

    let started = std::time::Instant::now();
    let mut markers = Vec::new();

    for lockfile in lockfiles {
        let now = match vulnerabilities(dir, &dir.join(lockfile)) {
            Ok(ids) => ids,
            Err(error) => return Run::skipped(Kind::Deps, error),
        };

        let before = base_vulnerabilities(dir, base, lockfile);

        markers.extend(now.difference(&before).map(|id| Marker {
            path: lockfile.clone(),
            line: 1,
            text: format!("vulnerable dependency: {id}"),
        }));
    }

    Run {
        kind: Kind::Deps,
        command: format!("osv-scanner --lockfile {}", lockfiles.join(" ")),
        state: if markers.is_empty() { State::Pass } else { State::Fail },
        failed: Some(markers.len() as u64),
        seconds: started.elapsed().as_secs_f64(),
        markers,
        key: lockfiles_key(dir, lockfiles),
        ..Run::default()
    }
}

/// Vulnerabilities of the base's LOCKFILE, kept under its name: osv-scanner reads the format from it.
fn base_vulnerabilities(dir: &Path, base: &str, lockfile: &str) -> BTreeSet<String> {
    let text = git(dir, &["show", &format!("{base}:{lockfile}")]);
    if text.is_empty() {
        return BTreeSet::new();
    }

    let Ok(scratch) = crate::infra::paths::Scratch::new("osv") else {
        return BTreeSet::new();
    };

    let name = lockfile.rsplit('/').next().unwrap_or(lockfile);
    let copy = scratch.join(name);

    // host file: a new scratch dir of codehead, before the scan runs
    let _ = std::fs::write(&copy, text);

    vulnerabilities(&scratch, &copy).unwrap_or_default()
}

/// Vulnerability ids osv-scanner reports for LOCKFILE. Exit 0: none, 1: some, 128: 0 packages.
fn vulnerabilities(dir: &Path, lockfile: &Path) -> Result<BTreeSet<String>, String> {
    let mut command = run::low_priority(dir, "osv-scanner");

    command.args(["--format", "json", "--lockfile"]).arg(lockfile);

    // its stdout apart and uncut: the report is 1 JSON value, the log goes to stderr
    let output = crate::infra::process::run(command, None, SCAN_TIMEOUT)?;

    scanned(
        output.code,
        &String::from_utf8_lossy(&output.stdout),
        &String::from_utf8_lossy(&output.stderr),
    )
}

/// What a finished osv-scanner (exit CODE) found. Err: it failed, or its report cannot be read.
fn scanned(code: Option<i32>, stdout: &str, stderr: &str) -> Result<BTreeSet<String>, String> {
    match code {
        Some(128) => Ok(BTreeSet::new()),
        Some(0) if stdout.trim().is_empty() => Ok(BTreeSet::new()),
        Some(0 | 1) => vulnerability_ids(stdout)
            .filter(|ids| code == Some(0) || !ids.is_empty())
            .ok_or_else(|| "osv-scanner: its report cannot be read".to_string()),
        _ => Err(format!("osv-scanner failed: {}", last_line(stderr))),
    }
}

/// The ids in osv-scanner's JSON TEXT (log lines around the JSON skipped). None: 0 JSON in it.
pub(crate) fn vulnerability_ids(text: &str) -> Option<BTreeSet<String>> {
    let start = if text.starts_with('{') {
        0
    } else {
        text.find("\n{")? + 1
    };

    let report: serde_json::Value = serde_json::Deserializer::from_str(&text[start..])
        .into_iter()
        .next()?
        .ok()?;

    let ids = report["results"]
        .as_array()
        .into_iter()
        .flatten()
        .flat_map(|result| result["packages"].as_array().into_iter().flatten())
        .flat_map(|package| package["vulnerabilities"].as_array().into_iter().flatten())
        .filter_map(|vulnerability| vulnerability["id"].as_str().map(String::from))
        .collect();

    Some(ids)
}

fn failed_tool(kind: Kind, tool: &str, output: &run::Output) -> Run {
    Run::skipped(kind, format!("{tool} failed: {}", last_line(&output.text)))
}

fn last_line(text: &str) -> &str {
    text.lines()
        .rev()
        .find(|line| !line.trim().is_empty())
        .unwrap_or("0 output")
}

fn git(dir: &Path, args: &[&str]) -> String {
    crate::infra::git::stdout(dir, args).unwrap_or_default()
}

#[cfg(test)]
#[path = "checks_security_tests.rs"]
mod tests;
