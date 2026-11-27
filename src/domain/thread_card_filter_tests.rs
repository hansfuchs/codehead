use super::*;

fn card(id: &str, repo: &str, busy: bool) -> Card {
    Card {
        id: id.into(),
        title: id.into(),
        repo: Some(PathBuf::from(repo)),
        agents: AgentActivity {
            busy,
            ..Default::default()
        },
        ..Default::default()
    }
}

/// `repo:` and `is:` narrow the cards; the other words stay the fuzzy match.
#[test]
fn repo_and_is_tokens_narrow_the_cards() {
    let cards = vec![
        card("fix-a", "/x/payd", true),
        card("fix-b", "/x/payd", false),
        card("fix-c", "/x/site", true),
    ];

    assert_eq!(filter(&cards, "repo:pay"), vec![0, 1]);
    assert_eq!(filter(&cards, "is:work"), vec![0, 2]);
    assert_eq!(filter(&cards, "repo:payd is:working"), vec![0]);
    assert_eq!(filter(&cards, "repo:site fix"), vec![2]);
}
