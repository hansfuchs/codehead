use super::*;

fn agent(name: &str, harness: &str) -> Agent {
    Agent {
        name: name.into(),
        harness: harness.into(),
        account: None,
        model: None,
        color: None,
        mode: String::new(),
        prompt: None,
        last_seen: None,
        unsandboxed: false,
    }
}

#[test]
fn grouped_by_harness_a_to_z() {
    let agents = [
        agent("nova", "codex"),
        agent("Amon", "claude"),
        agent("lilith", "claude"),
    ];
    let all = groups(&agents, |_| true);

    assert_eq!(all, vec![("claude".into(), vec![1, 2]), ("codex".into(), vec![0])]);

    let filtered = groups(&agents, |agent| matches(agent, "cod"));

    assert_eq!(filtered, vec![("codex".into(), vec![0])]);

    // 2 columns of 20 in 41: claude in 1 row, codex below
    let wide = grid(&groups(&agents, |_| true), 20, CARD_H, 41);

    assert_eq!(wide.heads, vec![(0, "claude · 2".into()), (8, "codex · 1".into())]);
    assert_eq!(wide.places, vec![(1, 0, 1), (2, 21, 1), (0, 0, 9)]);
    assert_eq!(wide.height, 15);

    // tight: the next heading right below the cards
    let tight = tight_grid(&groups(&agents, |_| true), 20, CARD_H, 41);

    assert_eq!(tight.heads, vec![(0, "claude · 2".into()), (7, "codex · 1".into())]);
    assert_eq!(tight.places, vec![(1, 0, 1), (2, 21, 1), (0, 0, 8)]);
    assert_eq!(tight.height, 14);
}

#[test]
fn the_name_row_ends_in_the_sandbox_badge_yellow_when_off() {
    use crate::infra::sandbox::Status;

    let on = badged_row("amon", 30, &Status::Os, theme::bold());
    let off = badged_row(
        "amon",
        30,
        &Status::Missing("bwrap not installed".into()),
        theme::bold(),
    );

    assert_eq!(on[0].content.trim(), "amon");
    assert_eq!(on[1].content, " ⛨ os");
    assert_eq!(off[1].content, " ⚠ unsandboxed");
    assert_eq!(off[1].style.fg, Some(theme::pal().yellow));
    assert_ne!(on[1].style.fg, Some(theme::pal().yellow));
}

#[test]
fn an_agent_whose_file_turns_the_sandbox_off_is_unsandboxed() {
    let status = crate::infra::sandbox::status(true);

    assert_eq!(status.map(|status| status.badge()), Some("⚠ unsandboxed".to_string()));
}

#[test]
fn an_account_is_a_group_of_its_own_and_matches_its_name() {
    let mut work = agent("vex", "claude");

    work.account = Some("work".into());
    let agents = [agent("Amon", "claude"), work];
    let all = groups(&agents, |_| true);
    let filtered = groups(&agents, |agent| matches(agent, "work"));

    assert_eq!(all, vec![("claude".into(), vec![0]), ("claude@work".into(), vec![1])]);
    assert_eq!(filtered, vec![("claude@work".into(), vec![1])]);
}
