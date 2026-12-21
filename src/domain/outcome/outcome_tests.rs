use serde_json::json;

use super::{Program, Sort, check_name, checks, class, command::programs, reads_of, search_of};

fn sort(command: &str) -> Sort {
    class("Bash", &json!({ "command": command })).sort
}

#[test]
fn a_command_has_the_kind_of_its_work() {
    assert_eq!(sort("cargo test --bin codehead | tail -20"), Sort::Checked);
    assert_eq!(sort("cd web && pnpm run lint:css"), Sort::Checked);
    assert_eq!(sort("python3 -m pytest tests"), Sort::Checked);
    assert_eq!(sort("pnpm install"), Sort::Ran);
    assert_eq!(sort("npm install eslint"), Sort::Ran);
    assert_eq!(sort("cargo fmt"), Sort::Ran);
    assert_eq!(sort("cargo fmt --check"), Sort::Checked);
    assert_eq!(sort("rg -n open_runs src | head"), Sort::Looked);
    assert_eq!(sort("sed -n 1,40p src/main.rs; git log --oneline"), Sort::Looked);
    assert_eq!(sort("sed -i s/a/b/ src/main.rs"), Sort::Ran);
    assert_eq!(sort("find . -name a -delete"), Sort::Ran);
    assert_eq!(sort("git commit -m 'one'"), Sort::Committed);
    assert_eq!(sort("git pull --rebase"), Sort::Took);
    assert_eq!(sort("gh pr checks 12 --watch"), Sort::Ci);
    assert_eq!(sort("python3 - <<'E'\nprint(1)\nE"), Sort::Tried);
    assert_eq!(sort("bash /tmp/a.sh"), Sort::Tried);
    assert_eq!(sort("node scripts/make.js"), Sort::Ran);
}

#[test]
fn the_same_check_shares_a_row_and_another_folder_does_not() {
    let same = |command: &str| class("Bash", &json!({ "command": command })).same;

    assert_eq!(same("cargo test 2>&1 | tail -5"), same("cargo test | grep failed"));
    assert_ne!(same("cargo test"), same("cargo test one"));
    assert_ne!(same("cd web && cargo test"), same("cargo test"));
}

#[test]
fn the_agents_bookkeeping_draws_nothing() {
    for name in [
        "TodoWrite",
        "ToolSearch",
        "mcp__codehead__send",
        "mcp__claude-artifacts__guide",
    ] {
        assert_eq!(class(name, &json!({})).sort, Sort::Hidden, "{name}");
    }

    assert_eq!(
        class("mcp__claude-artifacts__publish_files", &json!({})).sort,
        Sort::Published
    );
    assert_eq!(class("mcp__other__thing", &json!({})).sort, Sort::Ran);
}

#[test]
fn a_check_has_a_short_name() {
    let name = |command: &str| checks(command).first().map_or_default(check_name);

    assert_eq!(name("cargo test --test tidy"), "tests");
    assert_eq!(name("cargo clippy --all-targets"), "clippy");
    assert_eq!(name("just check"), "just check");
    assert_eq!(name("npx tsc --noEmit"), "types");
}

#[test]
fn searches_and_reads_say_what_they_were_after() {
    let first = |command: &str| -> Program { programs(command).remove(0) };

    assert_eq!(
        search_of(&first("rg -n 'fn open_runs' src")).as_deref(),
        Some("fn open_runs")
    );
    assert_eq!(search_of(&first("find . -name '*.rs'")).as_deref(), Some("*.rs"));
    assert_eq!(
        reads_of(&first("sed -n 10,40p src/main.rs")),
        [("src/main.rs".to_string(), "10 to 40".to_string())]
    );
}
