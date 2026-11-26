use super::*;

fn gate_of(line: &str) -> Result<Gate, String> {
    gate(&line.split_whitespace().map(String::from).collect::<Vec<_>>())
}

#[test]
fn reads_and_safe_keys_run_at_once() {
    for line in [
        "config --get user.name",
        "config user.name",
        "config --list",
        "config get core.editor",
        "config user.email a@b",
        "config branch.feat.remote origin",
        "config --unset push.default",
        "remote -v",
        "remote get-url origin",
        "remote",
    ] {
        assert_eq!(gate_of(line), Ok(Gate::Run), "{line}");
    }
}

#[test]
fn keys_that_run_programs_and_remote_changes_ask_the_owner() {
    for line in [
        "config core.sshCommand x",
        "config core.fsmonitor ./x",
        "config set core.hooksPath .h",
        "config --add alias.x !sh",
        "config --remove-section user",
        "remote add other /home/me/other",
        "remote set-url origin x",
    ] {
        assert!(matches!(gate_of(line), Ok(Gate::Ask(_))), "{line}");
    }
}

#[test]
fn global_files_and_editors_never_run() {
    for line in ["config --global user.name x", "config --file /tmp/x a.b c", "config -e"] {
        assert!(gate_of(line).is_err(), "{line}");
    }
}
