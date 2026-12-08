//! The repo map (MCP tool `repo_map`): 1 line per file with its top-level symbols, from
//! universal-ctags over the tracked files, files with the most symbols first, cut to a budget
//! (~1k tokens by default). The agent sees where things are without a grep walk. 0 ctags: an
//! error that says so (0 map beats a wrong one).

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::Path;

/// Default chars of a map (~1k tokens).
pub(crate) const BUDGET: usize = 4000;

/// Kinds of symbols a map lists: the ones an agent navigates by.
const KINDS: [&str; 12] = [
    "function",
    "method",
    "struct",
    "enum",
    "trait",
    "class",
    "interface",
    "type",
    "typedef",
    "implementation",
    "macro",
    "constant",
];

/// Symbols per file from ctags' JSON LINES (`--output-format=json`): path → names in order.
pub(crate) fn symbols(lines: &str) -> BTreeMap<String, Vec<String>> {
    let mut files: BTreeMap<String, Vec<String>> = BTreeMap::new();

    for line in lines.lines() {
        let Ok(tag) = serde_json::from_str::<serde_json::Value>(line) else {
            continue;
        };

        let (Some(name), Some(path)) = (tag["name"].as_str(), tag["path"].as_str()) else {
            continue;
        };

        let kind = tag["kind"].as_str().unwrap_or_default();

        // members of a type (a scope): the type stands for them
        if !KINDS.contains(&kind) || (tag.get("scope").is_some() && kind != "method") {
            continue;
        }

        files.entry(path.to_string()).or_default().push(name.to_string());
    }

    files
}

/// FILES as map lines, max. BUDGET chars: the files of TOUCHED first (the thread's own work,
/// marked `*`), then the files with the most symbols.
pub(crate) fn render(files: &BTreeMap<String, Vec<String>>, budget: usize, touched: &[String]) -> String {
    let mut ranked: Vec<(String, &Vec<String>)> = files
        .iter()
        .map(|(path, names)| {
            let shown = if touched.contains(path) {
                format!("* {path}")
            } else {
                path.clone()
            };

            (shown, names)
        })
        .collect();

    ranked.sort_by(|left, right| {
        let mine = |path: &String| !path.starts_with("* ");

        mine(&left.0)
            .cmp(&mine(&right.0))
            .then(right.1.len().cmp(&left.1.len()))
            .then(left.0.cmp(&right.0))
    });

    let mut text = String::new();
    let mut left_out = 0;

    for (path, names) in ranked {
        let line = format!("{path}: {}\n", names.join(" "));

        if text.len() + line.len() > budget {
            left_out += 1;
            continue;
        }

        text.push_str(&line);
    }

    if left_out > 0 {
        let _ = writeln!(text, "… {left_out} more files (raise `budget`, or grep)");
    }

    text
}

/// The map of DIR's tracked files, max. BUDGET chars (blocking, ctags max. LIMIT). ctags runs in the checks'
/// sandbox (the agent wrote DIR: a symlink to a key there, a `.ctags.d` regex that prints every
/// line), on regular files only, with 0 option file and 0 file name read as an option.
pub(crate) fn build(dir: &Path, budget: usize, limit: std::time::Duration) -> Result<String, String> {
    let staged = crate::domain::changes::git(dir, &["ls-files", "-s", "-z"])?;
    let files: Vec<&str> = staged
        .split('\0')
        .filter_map(|entry| entry.split_once('\t'))
        .filter(|(meta, name)| (meta.starts_with("100644") || meta.starts_with("100755")) && !name.starts_with('-'))
        .map(|(_, name)| name)
        .collect();
    let files = files.join("\n");
    let mut command = crate::engine::checks::low_priority_in(dir, &[], "ctags");

    command.args([
        "--options=NONE",
        "--links=no",
        "--output-format=json",
        "--fields=+nKZ",
        "-f",
        "-",
        "-L",
        "-",
    ]);

    let tags = crate::infra::process::run(command, Some(files.as_bytes()), limit)
        .and_then(|out| out.text("ctags", limit))
        .map_err(|error| format!("{error} · install universal-ctags for the repo map"))?;

    // the thread's own files: changed since its base (committed or not)
    let base = crate::engine::checks::base_commit(dir).unwrap_or_else(|| "HEAD".into());
    let touched: Vec<String> = crate::infra::git::stdout(dir, &["diff", "--name-only", &base])
        .unwrap_or_default()
        .lines()
        .map(String::from)
        .collect();

    Ok(render(&symbols(&tags), budget, &touched))
}

/// A repo map's ctags run: its deadline.
pub(crate) const CTAGS_MAX: std::time::Duration = std::time::Duration::from_mins(2);

#[cfg(test)]
#[path = "repo_map_tests.rs"]
mod tests;
