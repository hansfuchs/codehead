use super::*;

fn local(line: &str) -> bool {
    let command: Vec<OsString> = line.split_whitespace().map(OsString::from).collect();

    local_read(&command)
}

#[test]
fn config_reads_run_in_the_sandbox() {
    for line in [
        "config --get remote.origin.url",
        "config remote.origin.url",
        "config get remote.origin.url",
        "config list --show-origin",
        "config -l",
        "config --type=bool --get core.bare",
        "config -f .gitmodules --get-regexp path",
        "config --default x --get user.name",
        "config --local core.hooksPath",
        "config --type bool core.bare",
        "config get --all remote.origin.url",
        "config get --all --show-names --regexp --value x --fixed-value remote",
    ] {
        assert!(local(line), "{line}");
    }
}

#[test]
fn config_writes_and_unknown_options_go_to_the_host() {
    for line in [
        "config user.name x",
        "config set user.name x",
        "config --unset user.name",
        "config --fixed-value user.name x y",
        "config --add remote.origin.fetch x",
        "config --rename-section a b",
        "config -e",
        "config --edit",
        "config --comment x user.name y",
        "config -f",
        "config",
    ] {
        assert!(!local(line), "{line}");
    }
}

#[test]
fn remote_listings_and_urls_run_in_the_sandbox_the_rest_in_the_host() {
    for line in [
        "remote",
        "remote -v",
        "remote get-url origin",
        "remote get-url --push origin",
        "remote show -n origin",
    ] {
        assert!(local(line), "{line}");
    }

    for line in [
        "remote add x url",
        "remote set-url origin url",
        "remote remove origin",
        "remote show origin",
        "remote update",
        "remote prune origin",
    ] {
        assert!(!local(line), "{line}");
    }
}
