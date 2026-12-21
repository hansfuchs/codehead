use super::{commits, formatter, heredoc, programs, takes};

fn lines(command: &str) -> Vec<String> {
    programs(command).iter().map(super::Program::line).collect()
}

#[test]
fn a_command_gives_its_programs_without_scenery_pipes_targets_and_heredoc_text() {
    assert_eq!(
        lines("cd src && RUST_LOG=1 timeout 580 cargo test chat 2>&1 | tail -3"),
        ["cargo test chat", "tail -3"]
    );
    assert_eq!(
        lines("python3 - <<'E'\nimport os; os.remove('x')\nE\ngit status"),
        ["python3 -", "git status"]
    );
    assert_eq!(lines("for i in 1 2; do ./run.sh $i; done > out.txt"), ["./run.sh $i"]);
    assert_eq!(lines("cd src; export A=1; true"), [""; 0]);
}

#[test]
fn a_heredoc_keeps_its_interpreter_and_its_text() {
    let script = heredoc("cd x\npython3 - <<'E'\nprint(1)\nprint(2)\nE\nls");

    assert_eq!(script, Some(("python3".into(), "print(1)\nprint(2)".into())));
    assert_eq!(heredoc("cat <<< word"), None);
}

#[test]
fn git_that_brings_files_is_not_a_commit() {
    assert!(takes("cd x && git -C ../y checkout main"));
    assert!(!takes("git stash list") && !takes("git status"));
    assert!(commits("git add a && git commit -m 'reset x'") && !takes("git commit -m 'git checkout'"));
}

#[test]
fn only_a_command_that_formats_and_nothing_else_is_a_formatter() {
    assert_eq!(formatter("cargo fmt 2>&1 | tail -2").as_deref(), Some("cargo fmt"));
    assert_eq!(formatter("npx prettier --write src").as_deref(), Some("npx prettier"));
    assert_eq!(formatter("cargo fmt --check"), None);
    assert_eq!(formatter("sed -i s/a/b/ x.rs; cargo fmt"), None);
}

#[test]
fn a_shift_in_quotes_opens_no_heredoc() {
    let found = lines("echo \"a << b\"\ncargo test");

    assert!(found.iter().any(|line| line.starts_with("cargo")), "{found:?}");
    assert_eq!(heredoc("echo \"a << b\"\ncargo test"), None);
}
