use super::*;

fn gh(words: &[&str]) -> Result<(), String> {
    let words: Vec<String> = words.iter().map(|word| (*word).to_string()).collect();

    check_gh(&words, Some("o/r"), None)
}

/// A value flag the check did not know took the next flag as its value in gh, while the check skipped a word.
#[test]
fn a_flag_as_another_flags_value_hides_nothing() {
    for refused in [
        &[
            "pr",
            "create",
            "--dry-run",
            "--head",
            "--title",
            "--body-file=/home/me/x",
            "--title=t",
        ][..],
        &["pr", "create", "-H", "-t", "-F/home/me/x"],
        &["pr", "create", "-dF", "/home/me/x"],
        &["pr", "list", "--search", "--title", "-R", "owner/other"],
        &["pr", "view", "--json", "--title", "https://github.com/o/other/pull/1"],
        &["pr", "view", "--title", "https://github.com/o/other/pull/1"],
        &["pr", "diff", "--allow-escape-sequences"],
        &["pr", "comment", "--delete-last", "--yes"],
        &["run", "view", "o/other#1"],
    ] {
        assert!(gh(refused).is_err(), "{refused:?}");
    }

    for allowed in [
        &["pr", "create", "-dt", "--web", "-b--body-file=x", "--draft=false"][..],
        &[
            "pr",
            "create",
            "--head",
            "feat/x",
            "-B=main",
            "-l",
            "bug",
            "--reviewer",
            "o/team",
        ],
        &["pr", "checks", "--watch", "-i", "10", "--required"],
        &["pr", "list", "-S", "is:open author:me", "-L5"],
        &["run", "view", "12", "--log-failed", "-j", "3"],
        &["pr", "create", "--help"],
    ] {
        assert_eq!(gh(allowed), Ok(()), "{allowed:?}");
    }
}

/// jq reads gh's env: the space's token, the owner's variables.
#[test]
fn a_jq_filter_never_reads_the_env() {
    for refused in [
        &["pr", "list", "--json", "number", "--jq", "env.GH_TOKEN"][..],
        &["pr", "list", "--json", "number", "--jq=[.[]|$ENV.GH_TOKEN|@base64]"],
        &["api", "user", "-iq", "env|explode"],
        &["api", "user", "-q\"\\(env)\""],
        &["auth", "status", "--json", "hosts", "--jq", "env.GH_TOKEN"],
    ] {
        assert!(gh(refused).is_err(), "{refused:?}");
    }

    assert_eq!(gh(&["api", "repos/o/r/pulls", "-q", ".[].environment/2"]), Ok(()));
}

#[test]
fn a_search_stays_in_the_repo() {
    for refused in ["repo:o/other", "is:open REPO:o/other", "(org:o)", "x\" user:me"] {
        assert!(gh(&["pr", "list", "--search", refused]).is_err(), "{refused}");
        assert!(gh(&["issue", "list", "--label", refused]).is_err(), "{refused}");
    }

    assert_eq!(gh(&["pr", "list", "--head", "my-org:feature"]), Ok(()));
}

#[test]
fn an_encoded_climb_leaves_no_repo() {
    assert!(gh(&["api", "repos/o/r/%2E%2e/other/contents/x"]).is_err());
}
