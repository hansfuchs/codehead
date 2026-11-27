//! The ship gate (guardrails 1, 3, 4, 6): what blocks a ship now, the overrides, the PR body's
//! evidence section.

use std::fmt::Write as _;

use super::ledger::{self, Ledger, Override};

const SOURCE_EXTENSIONS: [&str; 22] = [
    "rs", "ts", "tsx", "js", "jsx", "mjs", "cjs", "py", "go", "rb", "java", "kt", "swift", "c", "cc", "cpp", "h",
    "hpp", "cs", "php", "scala", "ex",
];

/// What blocks a ship, and whether an override covers it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Gate {
    /// `tests ✗ 2/12`, `2 unread files`, … (empty: green).
    pub items: Vec<String>,
    /// An override for the current tree covers every item.
    pub overridden: bool,
}

impl Gate {
    pub(crate) fn blocked(&self) -> bool {
        !self.items.is_empty() && !self.overridden
    }

    /// `ship gate: tests ✗ · 2 unread files`.
    pub(crate) fn summary(&self) -> String {
        format!("ship gate: {}", self.items.join(" · "))
    }
}

/// Source files among CHANGED when 0 test file changed (guardrail 4); else empty.
pub(crate) fn untested(changed: &[String]) -> Vec<String> {
    let is_test = |path: &str| {
        let lower = path.to_lowercase();

        lower.contains("test") || lower.contains("spec")
    };

    if changed.iter().any(|path| is_test(path)) {
        return Vec::new();
    }

    changed
        .iter()
        .filter(|path| {
            path.rsplit_once('.')
                .is_some_and(|(_, extension)| SOURCE_EXTENSIONS.contains(&extension))
        })
        .cloned()
        .collect()
}

/// The gate for LEDGER, the worktree at TREE (None: unknown), UNREAD files in the changes view,
/// EXTRA items (the benches' `bench due: x`, regressions).
pub(crate) fn evaluate(ledger: Option<&Ledger>, tree: Option<&str>, unread: usize, extra: Vec<String>) -> Gate {
    let mut items = Vec::new();

    match ledger {
        None => items.push("checks never ran".to_string()),
        Some(ledger) => ledger_items(ledger, tree, &mut items),
    }

    items.extend(extra);

    if unread > 0 {
        items.push(format!("{unread} unread file{}", if unread == 1 { "" } else { "s" }));
    }

    let overridden = ledger.and_then(|ledger| ledger.overrides.last()).is_some_and(|last| {
        tree.is_some_and(|tree| tree == last.tree) && items.iter().all(|item| last.items.contains(item))
    });

    Gate { items, overridden }
}

fn ledger_items(ledger: &Ledger, tree: Option<&str>, items: &mut Vec<String>) {
    if ledger.unconfirmed {
        items.push("checks not confirmed (.codehead/checks.toml)".into());
    }

    if !ledger.config_error.is_empty() {
        items.push("checks.toml does not parse".into());
    }

    if tree.is_some_and(|tree| tree != ledger.tree) || ledger.at == 0 {
        items.push(if ledger.is_running() {
            "checks run".into()
        } else {
            "checks stale".into()
        });
    }

    items.extend(ledger.red().into_iter().map(super::Run::badge));

    if !ledger.untested.is_empty() {
        let count = ledger.untested.len();

        items.push(format!(
            "{count} source file{} changed, 0 test change",
            if count == 1 { "" } else { "s" }
        ));
    }
}

/// The owner ships thread ID despite ITEMS at worktree TREE: the override goes into the ledger
/// (and from there into the PR body).
pub(crate) fn add_override(id: &str, items: &[String], tree: &str) {
    let record = Override {
        at: crate::engine::now_ms(),
        by: "owner".into(),
        tree: tree.to_string(),
        items: items.to_vec(),
    };

    ledger::update(id, |ledger| ledger.overrides.push(record));
}

/// The PR body's evidence section of thread ID: the ledger table and every override.
pub(crate) fn pr_section(id: &str) -> String {
    let Some(ledger) = ledger::load(id) else {
        return String::new();
    };

    let mut text =
        String::from("### Evidence (codehead ran these)\n\n| check | result | command |\n| --- | --- | --- |\n");

    for run in &ledger.runs {
        let command = if run.command.is_empty() {
            run.note.clone()
        } else {
            format!("`{}`", run.command)
        };

        let _ = writeln!(
            text,
            "| {} | {} | {command} |",
            run.kind.label(),
            result_cell(&ledger, run)
        );
    }

    text.push_str(&crate::engine::bench::pr_rows(&ledger));

    if !ledger.untested.is_empty() {
        let _ = writeln!(
            text,
            "\n⚠ source changed without a test change: {}",
            ledger.untested.join(", ")
        );
    }

    for record in &ledger.overrides {
        let _ = writeln!(
            text,
            "\n**Shipped with an override** by {}: {}",
            record.by,
            record.items.join(", ")
        );
    }

    text
}

fn result_cell(ledger: &Ledger, run: &super::Run) -> String {
    let badge = run.badge();
    let result = badge.split_once(' ').map_or(badge.as_str(), |(_, result)| result);

    match ledger.base_run(run.kind) {
        Some(base) => format!(
            "{result} (base: {})",
            base.badge().split_once(' ').map_or("", |(_, result)| result)
        ),
        None => result.to_string(),
    }
}

#[cfg(test)]
#[path = "checks_gate_tests.rs"]
mod tests;
