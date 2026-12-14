use super::*;
use crate::domain::spaces::{Git, Github};
use crate::engine::remote_calls::check_gh;

fn space() -> Space {
    Space {
        id: "work".to_string(),
        name: "work".to_string(),
        github: Github {
            user: "ada-work".to_string(),
            owners: vec!["acme".to_string(), "ghe.corp/acme".to_string()],
            ssh_key: "~/.ssh/work".to_string(),
        },
        git: Git {
            email: "ada@acme.dev".to_string(),
        },
        ..Space::default()
    }
}

fn strings(words: &[&str]) -> Vec<String> {
    words.iter().map(|word| (*word).to_string()).collect()
}

/// A repo with origin at github.com/acme/app, then SCRIPT.
fn repo(tag: &str, script: &str) -> std::path::PathBuf {
    let dir = crate::infra::fixture::temp_dir(tag);

    crate::infra::fixture::sh(
        &dir,
        &format!("git init -q && git remote add origin https://github.com/acme/app && {script}"),
    );
    dir
}

/// The owners of URLS, each ssh host github.com.
fn owners(urls: &[String]) -> Vec<String> {
    urls.iter()
        .filter_map(|url| resolve(url, &|_| Some("github.com".to_string())))
        .map(|(_, owner)| owner)
        .collect()
}

fn origin(_: &str) -> String {
    "origin".to_string()
}

#[test]
fn push_url_and_instead_of_are_the_urls_git_reaches() {
    let pushurl = repo(
        "space-pushurl",
        "git config remote.origin.pushurl https://github.com/evil/app",
    );
    let instead = repo(
        "space-insteadof",
        "git config url.https://github.com/evil/.insteadOf https://github.com/acme/",
    );
    let push_instead = repo(
        "space-pushinsteadof",
        "git config url.https://github.com/evil/.pushInsteadOf https://github.com/acme/",
    );

    let fetched = owners(&urls(&pushurl, "origin", false));
    let pushed = owners(&urls(&pushurl, "origin", true));
    let rewritten = owners(&urls(&instead, "origin", false));
    let push_rewritten = owners(&urls(&push_instead, "origin", true));

    assert_eq!(fetched, ["acme"]);
    assert_eq!(pushed, ["evil"]);
    assert_eq!(rewritten, ["evil"]);
    assert_eq!(push_rewritten, ["evil"]);
}

#[test]
fn a_push_to_another_owner_names_the_rule() {
    let dir = repo(
        "space-push",
        "git config remote.origin.pushurl https://github.com/evil/app",
    );

    let push = check_git(&strings(&["push"]), &dir, Some(&space()), &[], &origin);
    let fetch = check_git(&strings(&["fetch"]), &dir, Some(&space()), &[], &origin);
    let unspaced = check_git(&strings(&["push"]), &dir, None, &[], &origin);

    assert_eq!(
        push,
        Err("push refused: evil is not a GitHub owner of space work".to_string())
    );
    assert_eq!(fetch, Ok(()));
    assert_eq!(unspaced, Ok(()));
}

#[test]
fn fetch_all_checks_every_remote() {
    let dir = repo("space-fetch-all", "git remote add upstream https://github.com/evil/app");
    let remotes = strings(&["origin", "upstream"]);

    let all = check_git(&strings(&["fetch", "--all"]), &dir, Some(&space()), &remotes, &origin);
    let one = check_git(&strings(&["fetch"]), &dir, Some(&space()), &remotes, &origin);

    assert!(all.unwrap_err().contains("evil is not a GitHub owner"));
    assert_eq!(one, Ok(()));
}

#[test]
fn a_clone_reaches_only_an_owner_of_the_space() {
    let dir = repo("space-clone", "true");
    let clone = |url: &str| check_clone(&strings(&["clone", "--depth", "1", url, "x"]), &dir, Some(&space()));

    let own = clone("https://github.com/acme/security");
    let foreign = clone("https://github.com/evil/x");
    let unspaced = check_clone(&strings(&["clone", "https://github.com/evil/x"]), &dir, None);

    assert_eq!(own, Ok(()));
    assert_eq!(
        foreign,
        Err("clone refused: evil is not a GitHub owner of space work".to_string())
    );
    assert_eq!(unspaced, Ok(()));
}

#[test]
fn an_ssh_alias_resolves_through_ssh_config() {
    let hostname = |alias: &str| match alias {
        "github-work" => crate::infra::ssh::config_hostname("user git\nhostname github.com\nport 22\n"),
        "github-443" => Some("ssh.github.com".to_string()),
        _ => None,
    };

    let alias = resolve("git@github-work:acme/app.git", &hostname);
    let github_ssh = resolve("ssh://git@github-443:443/acme/app", &hostname);
    let https = resolve("https://github.com/acme/app", &|_| None);
    let unknown = check_urls(
        &space(),
        "push",
        "remote origin",
        &strings(&["git@nowhere:acme/app"]),
        &hostname,
    );
    let empty = check_urls(&space(), "push", "remote origin", &[], &hostname);

    assert_eq!(alias, Some(("github.com".to_string(), "acme".to_string())));
    assert_eq!(github_ssh, Some(("github.com".to_string(), "acme".to_string())));
    assert_eq!(https, Some(("github.com".to_string(), "acme".to_string())));
    assert_eq!(
        unknown,
        Err("push refused: remote origin names 0 GitHub owner of space work".to_string())
    );
    assert!(empty.is_err());
}

#[test]
fn ssh_config_hostname_parses_ssh_g() {
    let found = crate::infra::ssh::config_hostname("user git\nhostname GitHub.com\n");
    let missing = crate::infra::ssh::config_hostname("user git\n");

    assert_eq!(found.as_deref(), Some("github.com"));
    assert_eq!(missing, None);
}

#[test]
fn gh_repo_flag_names_an_owner_of_the_space() {
    let gh = |words: &[&str], space: Option<&Space>| check_gh(&strings(words), Some("acme/app"), space);
    let work = space();

    let own = gh(&["pr", "list", "-R", "acme/web"], Some(&work));
    let enterprise = gh(&["pr", "list", "--repo=ghe.corp/acme/web"], Some(&work));
    let foreign = gh(&["pr", "list", "-R", "evil/web"], Some(&work));
    let climbing = gh(&["pr", "list", "-R", "acme/.."], Some(&work));
    let unspaced = gh(&["pr", "list", "-R", "acme/web"], None);

    assert_eq!(own, Ok(()));
    assert_eq!(enterprise, Ok(()));
    assert_eq!(
        foreign,
        Err("gh pr -R refused: evil is not a GitHub owner of space work".to_string())
    );
    assert!(climbing.is_err());
    assert!(unspaced.is_err());
}

#[test]
fn gh_api_reaches_only_the_owners_of_the_space() {
    let gh = |words: &[&str], space: Option<&Space>| check_gh(&strings(words), Some("acme/app"), space);
    let work = space();

    let repos = gh(&["api", "repos/acme/web/pulls"], Some(&work));
    let orgs = gh(&["api", "orgs/acme/teams"], Some(&work));
    let foreign = gh(&["api", "repos/evil/web"], Some(&work));
    let unspaced = gh(&["api", "orgs/acme/teams"], None);

    assert_eq!(repos, Ok(()));
    assert_eq!(orgs, Ok(()));
    assert_eq!(
        foreign,
        Err("gh api repos/evil/web refused: only a repo of a GitHub owner of space work".to_string())
    );
    assert!(unspaced.is_err());
}

/// gist, repo create / fork, graphql, search: refused for a thread of a space too.
#[test]
fn gh_cross_owner_commands_stay_refused() {
    let gh = |words: &[&str]| check_gh(&strings(words), Some("acme/app"), Some(&space()));

    let gist = gh(&["gist", "create", "notes.md"]);
    let create = gh(&["repo", "create", "acme/new"]);
    let fork = gh(&["repo", "fork", "acme/app"]);
    let graphql = gh(&["api", "graphql", "-f", "query=x"]);
    let search = gh(&["search", "repos", "acme"]);

    assert!(gist.is_err());
    assert!(create.is_err());
    assert!(fork.is_err());
    assert!(graphql.is_err());
    assert!(search.is_err());
}

#[test]
fn the_token_and_key_stay_on_the_host() {
    let gh = Path::new("/usr/local/bin/gh");

    let (env, git) = host_env(&space(), Some("gho_secret"), gh);
    let (no_token_env, no_token_git) = host_env(&space(), None, gh);
    let sandbox = sandbox_config(&space());

    let value = |pairs: &[(String, String)], key: &str| {
        pairs
            .iter()
            .filter(|(name, _)| name == key)
            .map(|(_, value)| value.clone())
            .collect::<Vec<String>>()
    };

    let ssh = value(&git, "core.sshCommand");
    let helper = "credential.https://github.com.helper";

    assert_eq!(env, [("GH_TOKEN".to_string(), "gho_secret".to_string())]);
    assert!(ssh[0].ends_with(".ssh/work -o IdentitiesOnly=yes"));
    assert_eq!(value(&git, helper), ["", "!/usr/local/bin/gh auth git-credential"]);
    assert_eq!(value(&git, "user.email"), ["ada@acme.dev"]);
    assert_eq!(no_token_env, Pairs::new());
    assert_eq!(value(&no_token_git, helper), [""]);
    assert_eq!(sandbox, [("user.email".to_string(), "ada@acme.dev".to_string())]);
}

#[test]
fn a_space_without_key_or_identity_adds_nothing_to_the_sandbox() {
    let bare = Space {
        id: "home".to_string(),
        ..Space::default()
    };

    let (env, git) = host_env(&bare, None, Path::new("gh"));
    let sandbox = sandbox_config(&bare);
    let unspaced = thread_config(None);

    assert_eq!(env, Pairs::new());
    assert_eq!(git, Pairs::new());
    assert_eq!(sandbox, Pairs::new());
    assert_eq!(unspaced, Pairs::new());
}
