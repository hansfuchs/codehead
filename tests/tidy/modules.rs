//! The module tree: every `.rs` file under `src` is a module of the crate (an orphan file is
//! never compiled: 0 clippy, 0 test sees it); 0 `#[expect]` (CLAUDE.md: fix the code).

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use crate::{Finding, Source};

/// Files under `src` that 0 `mod` declaration reaches from `src/main.rs`.
pub(crate) fn orphans(sources: &[Source]) -> Vec<Finding> {
    let known: HashSet<&Path> = sources.iter().map(|source| source.path.as_path()).collect();
    let mut reached: HashSet<PathBuf> = HashSet::new();
    let mut queue = vec![PathBuf::from("src/main.rs")];

    while let Some(path) = queue.pop() {
        if !reached.insert(path.clone()) {
            continue;
        }

        let Some(source) = sources.iter().find(|source| source.path == path) else {
            continue;
        };

        queue.extend(
            children(source)
                .into_iter()
                .filter(|child| known.contains(child.as_path())),
        );
    }

    sources
        .iter()
        .filter(|source| source.path.starts_with("src") && !reached.contains(&source.path))
        .map(|source| {
            source.finding(
                1,
                "0 `mod` reaches this file: it never compiles; delete it or declare it",
            )
        })
        .collect()
}

/// The files the `mod name;` lines of SOURCE name (a `#[path]` before one: its path).
fn children(source: &Source) -> Vec<PathBuf> {
    let dir = source.path.parent().unwrap_or(Path::new(""));
    let name = source
        .path
        .file_stem()
        .and_then(|stem| stem.to_str())
        .unwrap_or_default();
    let owns_dir = matches!(name, "mod" | "main");
    let base = if owns_dir { dir.to_path_buf() } else { dir.join(name) };
    let mut path_attribute: Option<String> = None;
    let mut found = Vec::new();

    for line in source.lines().iter().map(|line| line.trim()) {
        if let Some(rest) = line.strip_prefix("#[path = \"") {
            path_attribute = rest.split('"').next().map(String::from);
            continue;
        }

        let declared = line
            .trim_start_matches("pub(crate) ")
            .trim_start_matches("pub ")
            .strip_prefix("mod ")
            .and_then(|rest| rest.strip_suffix(';'));

        if let Some(module) = declared {
            found.push(module_file(dir, &base, module, path_attribute.take()));
        } else if !line.starts_with("#[") && !line.starts_with("//") {
            path_attribute = None;
        }
    }

    found
}

/// The file of `mod MODULE;` in a file of DIR whose children live in BASE: its `#[path]`
/// (relative to DIR), else `BASE/MODULE.rs`, else `BASE/MODULE/mod.rs`.
fn module_file(dir: &Path, base: &Path, module: &str, path: Option<String>) -> PathBuf {
    if let Some(file) = path {
        return dir.join(file);
    }

    let flat = base.join(format!("{module}.rs"));

    if flat.exists() || !base.join(module).is_dir() {
        flat
    } else {
        base.join(module).join("mod.rs")
    }
}

/// `#[expect(…)]` and `#![expect(…)]`: clippy flags only `#[allow]`.
pub(crate) fn expects(source: &Source) -> Vec<Finding> {
    source
        .lines()
        .iter()
        .enumerate()
        .filter(|(_, line)| {
            let line = line.trim();

            // `#[expect(…)]`, `#![expect(…)]`, `#[cfg_attr(…, expect(…))]`, after another attribute
            (line.starts_with("#[") || line.starts_with("#![")) && line.contains("expect(")
        })
        .map(|(index, _)| source.finding(index + 1, "`#[expect]`: fix the code (CLAUDE.md)"))
        .collect()
}

/// `#[path]` only attaches a test file (`#[cfg(test)] #[path = "x_tests.rs"] mod tests;`): a
/// module is its file in its folder, `mod.rs` style.
pub(crate) fn paths(source: &Source) -> Vec<Finding> {
    source
        .lines()
        .iter()
        .enumerate()
        .filter(|(_, line)| {
            let line = line.trim();

            line.starts_with("#[path = \"") && !line.contains("_tests.rs\"")
        })
        .map(|(index, _)| source.finding(index + 1, "`#[path]` for a module: move the file into its folder"))
        .collect()
}
