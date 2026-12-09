//! Dense code check (setting `density`): the blank lines a function needs between its steps
//! (setup, each multi-line block, the result), judged on the lines an agent added in its turn.
//! `fix` inserts them after the turn, `note` tells the agent at its next turn.

use std::path::Path;

mod cli;
mod mask;
mod rules;
mod turn;

pub(crate) use cli::main;
pub(crate) use rules::Finding;
pub(crate) use turn::after_turn;

/// What codehead does with dense code of an agent (setting `density`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Mode {
    Off,
    /// Tells the agent at its next turn.
    Note,
    /// Inserts the blank lines after the turn.
    #[default]
    Fix,
}

impl Mode {
    pub(crate) fn parse(text: &str) -> Option<Mode> {
        match text.trim() {
            "off" => Some(Mode::Off),
            "note" => Some(Mode::Note),
            "fix" => Some(Mode::Fix),
            _ => None,
        }
    }
}

/// The comment and string syntax of PATH's language (`mask` flags). None: 0 code file the check
/// knows (data, Markdown, lock files, minified code …).
fn syntax(path: &str) -> Option<u16> {
    use mask::{BACKTICK, CHAR, HASH, HEREDOC, RAW, SLASH, SPANS, TRIPLE, VERBATIM_SINGLE};

    if path.contains(".min.") {
        return None;
    }

    let extension = Path::new(path).extension()?.to_str()?;

    match extension {
        "rs" => Some(SLASH | RAW | CHAR | SPANS),
        "ts" | "tsx" | "mts" | "cts" | "js" | "jsx" | "mjs" | "cjs" => Some(SLASH | BACKTICK),
        "go" => Some(SLASH | BACKTICK | CHAR),
        "c" | "h" | "cc" | "cpp" | "hpp" | "java" => Some(SLASH | CHAR),
        "kt" | "kts" | "scala" | "swift" | "cs" => Some(SLASH | CHAR | TRIPLE),
        "dart" => Some(SLASH | TRIPLE),
        "py" => Some(HASH | TRIPLE),
        "rb" => Some(HASH | SPANS | HEREDOC),
        "sh" | "bash" | "zsh" => Some(HASH | SPANS | HEREDOC | BACKTICK | VERBATIM_SINGLE),
        _ => None,
    }
}

/// Generated code: a marker in its first lines.
fn generated(text: &str) -> bool {
    text.lines()
        .take(5)
        .any(|line| line.contains("@generated") || line.contains("DO NOT EDIT"))
}

/// The blank lines missing in TEXT of PATH, on lines ADDED says (0-based). None: a file the
/// check skips.
pub(crate) fn scan(path: &str, text: &str, added: impl Fn(usize) -> bool) -> Option<Vec<Finding>> {
    let syntax = syntax(path)?;

    if generated(text) {
        return None;
    }

    let texts: Vec<&str> = text.split('\n').map(|line| line.trim_end_matches('\r')).collect();
    let masked = mask::masked(&texts, syntax);
    let lines: Vec<rules::Line> = texts
        .iter()
        .zip(masked)
        .enumerate()
        .map(|(i, (text, masked))| rules::Line {
            text,
            added: added(i),
            masked,
        })
        .collect();

    Some(rules::findings(&lines))
}

/// TEXT with a blank line above each line of FINDINGS, the blank lines above a guard gone (its
/// line ending kept: `\r\n` stays).
pub(crate) fn fix(text: &str, findings: &[Finding]) -> String {
    let lines: Vec<&str> = text.split('\n').collect();
    let mut out = String::with_capacity(text.len() + findings.len() * 2);
    let mut dropped = vec![false; lines.len()];
    let blank = if text.contains("\r\n") { "\r\n" } else { "\n" };

    for finding in findings
        .iter()
        .filter(|finding| finding.rule == rules::Rule::AboveGuard)
    {
        for at in (0..finding.line).rev().take_while(|&at| lines[at].trim().is_empty()) {
            dropped[at] = true;
        }
    }

    for (i, line) in lines.iter().enumerate() {
        if dropped[i] {
            continue;
        }

        if findings
            .iter()
            .any(|finding| finding.line == i && finding.rule != rules::Rule::AboveGuard)
        {
            out.push_str(blank);
        }

        out.push_str(line);
        out.push('\n');
    }

    out.pop();

    out
}

/// Languages whose padding rules the repo at ROOT runs itself (`ESLint`
/// `padding-line-between-statements`, golangci-lint `wsl`, a codehead-style `tests/tidy`): file
/// extensions the check leaves to them.
fn own_linters(root: &Path) -> Vec<&'static str> {
    let holds = |names: &[&str], word: &str| names.iter().any(|name| file_holds(root, name, word));
    let mut skipped = Vec::new();

    if holds(
        &[
            "eslint.config.js",
            "eslint.config.mjs",
            "eslint.config.cjs",
            "eslint.config.ts",
            ".eslintrc",
            ".eslintrc.js",
            ".eslintrc.cjs",
            ".eslintrc.json",
            ".eslintrc.yml",
            "package.json",
        ],
        "padding-line-between-statements",
    ) {
        skipped.extend(["ts", "tsx", "mts", "cts", "js", "jsx", "mjs", "cjs"]);
    }

    if holds(
        &[".golangci.yml", ".golangci.yaml", ".golangci.toml", ".golangci.json"],
        "wsl",
    ) {
        skipped.push("go");
    }

    if root.join("tests/tidy").is_dir() {
        skipped.push("rs");
    }

    skipped
}

/// The file NAME in ROOT holds WORD.
fn file_holds(root: &Path, name: &str, word: &str) -> bool {
    crate::infra::agent_files::read_text(root, name).is_some_and(|text| text.contains(word))
}

/// PATH (from ROOT) left to a linter of the repo (`own_linters`).
fn linted(path: &str, linters: &[&str]) -> bool {
    Path::new(path)
        .extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| linters.contains(&extension))
}

#[cfg(test)]
#[path = "density_tests.rs"]
mod tests;
