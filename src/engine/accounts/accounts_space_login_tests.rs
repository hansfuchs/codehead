use super::{in_space, login_for, reach, resolve, works_in};
use crate::domain::spaces::Space;
use crate::engine::roster::Agent;

fn space(id: &str, subscriptions: &[&str]) -> Space {
    Space {
        id: id.into(),
        name: id.into(),
        subscriptions: subscriptions.iter().map(|key| (*key).to_string()).collect(),
        ..Space::default()
    }
}

fn agent(harness: &str, account: Option<&str>, only: Option<&str>) -> Agent {
    Agent {
        name: "amon".into(),
        harness: harness.into(),
        account: account.map(str::to_string),
        space: only.map(str::to_string),
        ..Agent::default()
    }
}

#[test]
fn login_for_without_space_keeps_the_agent_account() {
    let on_work = agent("claude", Some("work"), None);
    let plain = agent("codex", None, None);

    assert_eq!(login_for(&on_work, None), Ok(Some("work".into())));
    assert_eq!(login_for(&plain, None), Ok(None));
}

#[test]
fn resolve_picks_the_agent_account_else_the_first_of_its_harness() {
    let work = space("work", &["codex@work", "claude@work", "claude@work2"]);
    let bare = space("personal", &["claude"]);
    let spaces = [work.clone(), bare.clone()];

    let cases = [
        (agent("claude", Some("work2"), None), &work, Ok(Some("work2".into()))),
        (agent("claude", None, None), &work, Ok(Some("work".into()))),
        (agent("claude/opus", None, Some("work")), &work, Ok(Some("work".into()))),
        (agent("codex", None, None), &work, Ok(Some("work".into()))),
        (agent("claude", None, None), &bare, Ok(None)),
        (agent("gemini", None, None), &work, Ok(None)),
    ];

    for (agent, space, expected) in cases {
        assert_eq!(resolve(&agent, space, &spaces), expected, "{}", agent.harness);
    }
}

#[test]
fn resolve_refuses_another_space_and_a_missing_subscription() {
    let work = space("work", &["claude@work"]);
    let personal = space("personal", &["claude@personal"]);
    let spaces = [work.clone(), personal.clone()];

    let pinned = resolve(&agent("claude", None, Some("work")), &personal, &spaces);
    let codex = resolve(&agent("codex", None, None), &work, &spaces);

    assert_eq!(pinned, Err("amon works in work only".into()));
    assert_eq!(
        codex,
        Err("0 codex subscription in space work: settings › spaces › work".into())
    );
}

#[test]
fn resolve_migrates_an_account_agent_to_the_space_holding_its_account() {
    let work = space("work", &["claude@work"]);
    let personal = space("personal", &["claude@personal"]);
    let spaces = [work.clone(), personal.clone()];
    let on_work = agent("claude", Some("work"), None);
    let on_other = agent("claude", Some("other"), None);

    let at_work = resolve(&on_work, &work, &spaces);
    let at_home = resolve(&on_work, &personal, &spaces);
    let unassigned = resolve(&on_other, &personal, &spaces);

    assert_eq!(at_work, Ok(Some("work".into())));
    assert_eq!(at_home, Err("amon works in work only".into()));
    assert_eq!(unassigned, Ok(Some("personal".into())));
}

#[test]
fn in_space_takes_the_account_the_space_holds() {
    let work = space("work", &["claude@work"]);

    assert_eq!(in_space("claude", Some("work"), &work), Ok(Some("work".into())));
    assert_eq!(in_space("claude", Some("personal"), &work), Ok(Some("work".into())));
    assert!(in_space("codex", None, &work).is_err());
}

#[test]
fn reach_table_of_agent_and_thread_space() {
    let spaces = [space("work", &["claude@work"]), space("personal", &["claude"])];
    let only_work = agent("claude", None, Some("work"));
    let on_work_account = agent("claude", Some("work"), None);
    let any = agent("claude", None, None);
    let gemini = agent("gemini", None, Some("personal"));

    let cases = [
        (&only_work, Some("work"), true),
        (&only_work, Some("personal"), false),
        (&only_work, None, true),
        (&on_work_account, Some("work"), true),
        (&on_work_account, Some("personal"), false),
        (&any, Some("work"), true),
        (&any, Some("personal"), true),
        (&gemini, Some("work"), false),
        (&gemini, Some("personal"), true),
    ];

    let wrong: Vec<_> = cases
        .iter()
        .filter(|(member, thread, reaches)| reach(member, *thread, &spaces).is_ok() != *reaches)
        .map(|(member, thread, _)| (member.harness.clone(), member.space.clone(), *thread))
        .collect();

    assert!(wrong.is_empty(), "{wrong:?}");
}

#[test]
fn reach_refusal_names_the_rule_only() {
    let spaces = [space("work", &["claude@work"])];

    let refused = reach(&agent("claude", Some("work"), None), Some("personal"), &spaces);

    assert_eq!(
        refused,
        Err("@amon works in space work only: 0 agent of another space on this thread".into())
    );
}

#[test]
fn works_in_takes_the_agent_space_else_the_space_of_its_account() {
    let spaces = [space("work", &["codex@work"])];

    assert_eq!(
        works_in(&agent("codex", Some("work"), None), &spaces),
        Some("work".into())
    );
    assert_eq!(
        works_in(&agent("codex", Some("work"), Some("personal")), &spaces),
        Some("personal".into())
    );
    assert_eq!(works_in(&agent("codex", None, None), &spaces), None);
}
