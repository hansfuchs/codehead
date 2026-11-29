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
        "config branch.feat.merge refs/heads/feat",
        "config --unset push.default",
        "remote -v",
        "remote get-url origin",
        "remote show -n upstream",
        "config push.autoSetupRemote true",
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
        "config branch.feat.remote /home/me/other",
        "config branch.main.pushRemote git@elsewhere:x.git",
        "config branch.feat.mergeOptions -F/home/me/.ssh/id_ed25519",
        "config pull.twohead evil",
        "config user.signingkey x",
        "remote show git@github.com:other/private.git",
        "remote show ../other",
        "remote show origin",
        // an option with a value moves the key: `user.x` is the comment, `core.sshCommand` set
        "config --comment user.x core.sshCommand x",
        "config set --comment user.x core.sshCommand x",
        "config --worktree core.fsmonitor x",
        "config --type bool user.x core.sshCommand",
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

#[test]
fn an_abbreviated_file_option_never_leaves_the_repo_config() {
    for line in [
        "config --fil=/home/me/.bashrc user.name x",
        "config --glob user.name x",
        "config --file=x user.name y",
    ] {
        assert!(gate_of(line).is_err(), "{line}");
    }
}
