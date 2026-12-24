use serde_json::json;

use super::{Config, Issue, Kind, Phase, States, branch_name};

fn issue(id: &str, title: &str) -> Issue {
    Issue {
        id: id.into(),
        title: title.into(),
        ..Issue::default()
    }
}

#[test]
fn config_parses_kind_team_and_status_with_defaults() {
    let linear = Config::parse("[tracker]\nkind = \"linear\"\nteam = \"ENG\"\n").unwrap();
    let github = Config::parse("[tracker]\nkind = \"github\"\nstatus = false\n").unwrap();

    assert_eq!(
        (linear.kind, linear.team.as_str(), linear.status),
        (Kind::Linear, "ENG", true)
    );
    assert_eq!(linear.states().started, "In Progress");
    assert_eq!((github.kind, github.status), (Kind::Github, false));
    assert_eq!(github.states(), States::of(Kind::Github));
    assert!(Config::parse("[tracker]\nkind = \"jira\"\n").is_err());
}

#[test]
fn config_states_of_the_file_win_and_name_the_phase_before() {
    let text = "[tracker]\nkind = \"gitlab\"\n[tracker.states]\nstarted = \"doing\"\nreview = \"review\"\n";
    let states = Config::parse(text).unwrap().states();

    assert_eq!(states.name(Phase::Started), "doing");
    assert_eq!(states.before(Phase::Review), ["doing"]);
    assert_eq!(states.before(Phase::Done), ["doing", "review"]);
    assert_eq!(states.name(Phase::Done), "");
}

#[test]
fn branch_name_takes_the_trackers_own_else_id_and_slug() {
    let mut linear = issue("ENG-12", "Fix login");

    linear.branch = Some("hans/eng-12-fix-login".into());

    assert_eq!(branch_name(&linear, "feat"), "hans/eng-12-fix-login");
    assert_eq!(
        branch_name(&issue("12", "Crash on: empty  config!"), "fix"),
        "fix/12-crash-on-empty-config"
    );
    assert_eq!(branch_name(&issue("7", "!!!"), ""), "7");
    assert_eq!(
        branch_name(&issue("3", "one two three four five six seven"), ""),
        "3-one-two-three-four-five-six"
    );
}

#[test]
fn phase_labels_and_order() {
    assert_eq!(
        [Phase::Started, Phase::Review, Phase::Done].map(Phase::label),
        ["in progress", "in review", "done"]
    );
    assert!(Phase::Started < Phase::Review && Phase::Review < Phase::Done);
}

#[test]
fn github_parses_issues_and_comments() {
    let list = json!([{"number": 12, "title": "Bug", "body": "text", "url": "https://github.com/o/r/issues/12",
        "state": "OPEN", "author": {"login": "ana"}}])
    .to_string();
    let comments = json!({"comments": [{"id": "IC_1", "author": {"login": "bo"}, "body": "same here",
        "createdAt": "2026-11-01T10:00:00Z"}]})
    .to_string();

    let issues = super::github::parse_list(&list).unwrap();
    let parsed = super::github::parse_comments(&comments).unwrap();

    assert_eq!(
        (
            issues[0].id.as_str(),
            issues[0].state.as_str(),
            issues[0].author.as_str()
        ),
        ("12", "open", "ana")
    );
    assert_eq!((parsed[0].id.as_str(), parsed[0].author.as_str()), ("IC_1", "bo"));
    assert!(super::github::parse_list("not json").is_err());
}

#[test]
fn gitlab_parses_issues_and_drops_system_notes() {
    let list = json!([{"iid": 4, "title": "Bug", "description": "text", "web_url": "https://gitlab.com/o/r/-/issues/4",
        "state": "opened", "author": {"username": "ana"}}])
    .to_string();
    let notes = json!([
        {"id": 1, "system": true, "body": "added label", "author": {"username": "bot"}},
        {"id": 2, "system": false, "body": "repro", "author": {"username": "bo"}, "created_at": "2026-11-02"}
    ])
    .to_string();

    let issues = super::gitlab::parse_list(&list).unwrap();
    let parsed = super::gitlab::parse_comments(&notes).unwrap();

    assert_eq!((issues[0].id.as_str(), issues[0].body.as_str()), ("4", "text"));
    assert_eq!(parsed.len(), 1);
    assert_eq!((parsed[0].id.as_str(), parsed[0].body.as_str()), ("2", "repro"));
}

#[test]
fn linear_parses_issue_branch_and_sorts_comments() {
    let value = json!({"identifier": "ENG-1", "title": "T", "branchName": "ana/eng-1-t", "state": {"name": "Todo"},
        "creator": {"name": "Ana"}});
    let data = json!({"issue": {"comments": {"nodes": [
        {"id": "b", "body": "2nd", "user": {"name": "Bo"}, "createdAt": "2026-11-02"},
        {"id": "a", "body": "1st", "user": {"name": "Ana"}, "createdAt": "2026-11-01"}
    ]}}});

    let parsed = super::linear::issue_of(&value);
    let comments = super::linear::comments_of(&data);

    assert_eq!(parsed.branch.as_deref(), Some("ana/eng-1-t"));
    assert_eq!(parsed.state, "Todo");
    assert_eq!(
        comments.iter().map(|comment| comment.id.as_str()).collect::<Vec<_>>(),
        ["a", "b"]
    );
    assert_eq!(
        super::linear::data_of(r#"{"errors":[{"message":"bad key"}]}"#),
        Err("Linear: bad key".to_string())
    );
}

#[test]
fn linear_picks_a_state_by_name_else_by_type() {
    let states = [
        json!({"id": "s1", "name": "Doing", "type": "started"}),
        json!({"id": "s2", "name": "In Review", "type": "started"}),
        json!({"id": "s3", "name": "Shipped", "type": "completed"}),
    ];

    assert_eq!(
        super::linear::pick_state(&states, "in review", Phase::Review).as_deref(),
        Some("s2")
    );
    assert_eq!(
        super::linear::pick_state(&states, "Done", Phase::Done).as_deref(),
        Some("s3")
    );
    assert_eq!(
        super::linear::pick_state(&states, "", Phase::Started).as_deref(),
        Some("s1")
    );
    assert_eq!(super::linear::pick_state(&[], "Done", Phase::Done), None);
}

#[test]
fn image_links_in_order_once_relative_joined() {
    let text = "![a](https://x.io/1.png) <img src=\"/uploads/2.jpg\"> ![b](https://x.io/1.png) ![c](note.txt)";

    let links = super::image_links(text, "https://gitlab.com/o/r");

    assert_eq!(
        links,
        [
            "https://x.io/1.png",
            "https://gitlab.com/o/r/uploads/2.jpg",
            "https://gitlab.com/o/r/note.txt"
        ]
    );
    assert_eq!(super::image_links("![a](/x.png)", ""), Vec::<String>::new());
}

#[test]
fn image_tokens_go_only_to_the_trackers_hosts() {
    let authed = super::images::authed_for_tests;
    let github = "https://private-user-images.githubusercontent.com/1.png";

    assert_eq!(authed(Kind::Github, github, ""), Some(github.to_string()));
    assert!(authed(Kind::Linear, "https://uploads.linear.app/a.png", "").is_some());
    assert_eq!(authed(Kind::Github, "https://evil.com/github.com/1.png", ""), None);
    assert_eq!(authed(Kind::Linear, "https://x.io/a.png", ""), None);

    for url in [
        "https://evil.example?x=.githubusercontent.com",
        "https://evil.example#.githubusercontent.com",
        "https://evil.example\\.githubusercontent.com",
        "https://x.githubusercontent.com:y@evil.example",
        "http://x.githubusercontent.com/1.png",
    ] {
        assert_eq!(authed(Kind::Github, url, ""), None, "{url}");
    }
}

#[test]
fn gitlab_uploads_go_over_the_api_on_the_issues_host_only() {
    let authed = super::images::authed_for_tests;
    let base = "https://gitlab.com/group/sub/app";

    assert_eq!(
        authed(
            Kind::Gitlab,
            "https://gitlab.com/group/sub/app/uploads/abc123/shot.png",
            base
        )
        .as_deref(),
        Some("https://gitlab.com/api/v4/projects/group%2Fsub%2Fapp/uploads/abc123/shot.png")
    );
    assert_eq!(
        authed(Kind::Gitlab, "https://gitlab.com/-/project/42/uploads/abc/a.png", base).as_deref(),
        Some("https://gitlab.com/api/v4/projects/42/uploads/abc/a.png")
    );
    assert_eq!(
        authed(Kind::Gitlab, "https://evil.com/group/app/uploads/abc/a.png", base),
        None
    );
    assert_eq!(
        authed(Kind::Gitlab, "https://gitlab.com/group/app/-/raw/main/a.png", base),
        None
    );
}

#[test]
fn branch_prs_parse_states_of_both_forges() {
    let pr = |url: &str, state: &str, owner: &str, created: &str| json!({"url": url, "state": state, "createdAt": created, "headRepositoryOwner": {"login": owner}});
    let new = "2026-11-19T19:00:41Z";
    let github = json!([
        pr("u1", "MERGED", "Ana", new),
        pr("u2", "OPEN", "ana", new),
        pr("u3", "CLOSED", "ana", new),
        pr("fork", "MERGED", "stranger", new),
        pr("old", "MERGED", "ana", "2026-11-18T19:00:41Z"),
    ]);
    let gitlab = json!([{"web_url": "m1", "state": "opened"}, {"web_url": "m2", "state": "merged"}]);

    let since = crate::infra::gh::iso("2026-11-19T00:00:00Z");
    let from_github = super::branch_prs::parse_github(&github.to_string(), &["ana".into()], since).unwrap();
    let from_gitlab = super::branch_prs::parse_gitlab(&gitlab.to_string(), "").unwrap();

    assert_eq!(
        from_github.iter().map(|pr| (pr.merged, pr.open)).collect::<Vec<_>>(),
        [(true, false), (false, true), (false, false)]
    );
    assert_eq!((from_gitlab[0].open, from_gitlab[1].merged), (true, true));
    assert_eq!(super::branch_prs::encode("feat/a b"), "feat%2Fa%20b");
}

#[test]
fn reference_links_the_pr_per_kind() {
    let github = super::of_config(
        std::path::Path::new("."),
        Config::parse("[tracker]\nkind = \"github\"\n").unwrap(),
    );
    let linear = super::of_config(
        std::path::Path::new("."),
        Config::parse("[tracker]\nkind = \"linear\"\n").unwrap(),
    );

    assert_eq!(github.reference(&issue("12", "T")), "Closes #12");
    assert_eq!(linear.reference(&issue("ENG-1", "T")), "Fixes ENG-1");
}

#[test]
fn a_merge_request_from_a_strangers_fork_is_not_the_threads() {
    let mr = |url: &str, source: u64| json!({"web_url": url, "state": "merged", "source_project_id": source, "target_project_id": 1});
    let all = json!([
        mr("https://gitlab.com/group/app/-/merge_requests/1", 1),
        mr("https://gitlab.com/group/app/-/merge_requests/2", 2),
    ]);
    let count = |origin: &str| super::branch_prs::parse_gitlab(&all.to_string(), origin).unwrap().len();

    assert_eq!(count("git@gitlab.com:group/app.git"), 1);
    assert_eq!(count("https://gitlab.com/group/app\n"), 1);

    // the owner's fork is the origin: both are theirs
    assert_eq!(count("git@gitlab.com:me/app.git"), 2);
}

#[test]
fn an_issue_image_never_comes_from_a_local_address() {
    use super::images::{keeps_token, pin};

    for url in [
        "http://127.0.0.1:8080/x.png",
        "http://localhost/x.png",
        "http://2130706433/x.png",
        "http://[::1]/x.png",
        "http://192.168.1.4/x.png",
        "http://169.254.169.254/latest",
        "http://me@127.0.0.1/x.png",
        "http://%3127.0.0.1/x.png",
    ] {
        assert!(pin(url, None).is_err(), "{url}");
    }

    assert_eq!(
        pin("https://93.184.216.34/x.png", None),
        Ok(Some("93.184.216.34:443:93.184.216.34".into()))
    );
    assert_eq!(pin("http://10.0.0.5:8443/x.png", Some("10.0.0.5:8443")), Ok(None));
    assert!(pin("http://10.0.0.5:22/x.png", Some("10.0.0.5:8443")).is_err());
    assert!(keeps_token("https://git.corp/a", "https://git.corp/b"));
    assert!(!keeps_token("https://git.corp/a", "https://cdn.example/b"));
    assert!(!keeps_token("https://git.corp/a", "http://git.corp/b"));
}
