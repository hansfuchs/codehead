use super::*;

fn words(line: &str) -> Vec<String> {
    line.split_whitespace().map(String::from).collect()
}

/// git ARGS in CWD of the remotes dir `/r/.git/info/lefthook-remotes`, a thread of `acme`.
fn checked(line: &str, cwd: &str) -> Result<(), String> {
    let root = Path::new("/r/.git/info/lefthook-remotes");

    check(&words(line), Path::new(cwd), root, &["acme".into()], &|_| {
        vec!["origin".into()]
    })
}

/// lefthook's own calls: its clone of an org repo, the update of a clone.
#[test]
fn lefthooks_clone_fetch_and_checkout_pass() {
    let root = "/r/.git/info/lefthook-remotes";
    let clone = "/r/.git/info/lefthook-remotes/security-v1.1.0";

    let results = [
        checked(
            "clone --quiet --origin origin --depth 1 --branch v1.1.0 https://github.com/acme/security security-v1.1.0",
            root,
        ),
        checked("clone -q --depth=1 git@github.com:Acme/security.git security", root),
        checked("fetch --quiet --depth 1 origin v1.1.0", clone),
        checked("checkout FETCH_HEAD", clone),
    ];

    assert_eq!(results, [Ok(()), Ok(()), Ok(()), Ok(())]);
}

/// A repo of another owner, another host, an option that runs a program, a dir outside the
/// remotes dir, a push: refused.
#[test]
fn other_repos_options_and_dirs_are_refused() {
    let root = "/r/.git/info/lefthook-remotes";
    let clone = "/r/.git/info/lefthook-remotes/security";

    let refused = [
        checked("clone https://github.com/evil/security security", root),
        checked("clone https://evil.com/github.com/acme/security security", root),
        checked("clone -u touch https://github.com/acme/security security", root),
        checked(
            "clone --template=/tmp/t https://github.com/acme/security security",
            root,
        ),
        checked("clone https://github.com/acme/security ../../hooks", root),
        checked("clone https://github.com/acme/security security", clone),
        checked("checkout --orphan x", clone),
        checked("push origin main", clone),
        checked("fetch https://github.com/evil/x", clone),
    ];

    assert!(refused.iter().all(Result::is_err), "{refused:?}");
}

/// The remotes dir of a checkout's shared git dir, and a clone right in it: found; deeper: not.
#[test]
fn the_remotes_dir_of_a_thread_checkout_is_found() {
    let base = crate::infra::fixture::temp_dir("lefthook-root")
        .canonicalize()
        .expect("temp");

    crate::infra::fixture::sh(
        &base,
        "git init -q repo && mkdir -p repo/.git/info/lefthook-remotes/sec/x",
    );

    let root = base.join("repo/.git/info/lefthook-remotes");
    let checkouts = [base.join("repo")];

    let found = [&root, &root.join("sec"), &root.join("sec/x")].map(|cwd| root_of(cwd, &checkouts));

    assert_eq!(found, [Some(root.clone()), Some(root.clone()), None]);
}
