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

/// `is:review` and `is:done`: the agents' last report.
#[test]
fn is_review_and_is_done_narrow_the_cards() {
    let mut review = card("review", "/x/payd", false);
    let mut done = card("done", "/x/payd", false);

    review.completion.review = true;
    done.completion.done = true;

    let cards = [card("idle", "/x/payd", false), review, done];

    assert_eq!(filter(&cards, "is:review"), vec![1]);
    assert_eq!(filter(&cards, "is:done"), vec![2]);
}

/// The owner's mark wins over the landed state and the agents' reports: shipped by hand, open by
/// hand, never stale.
#[test]
fn the_owners_mark_wins_over_the_derived_status() {
    use crate::domain::landed::Land;
    use crate::engine::store::{Mark, MarkState};
    let now = 100 * 24 * 3600 * 1000;
    let mark = |state| Some(Mark { state, at: 1 });
    let landed = Card {
        land: Some(Land::Landed),
        mark: mark(MarkState::Open),
        ..card("landed", "/x/payd", false)
    };
    let dirty = Card {
        land: Some(Land::Dirty(3)),
        mark: mark(MarkState::Shipped),
        ..card("dirty", "/x/payd", false)
    };
    let idle = Card {
        land: Some(Land::Main),
        ..card("idle", "/x/payd", false)
    };
    let kept = Card {
        mark: mark(MarkState::Open),
        ..idle.clone()
    };

    assert!(!landed.shipped() && dirty.shipped());
    assert!(idle.stale(now) && !kept.stale(now));
    assert_eq!(filter(&[landed, dirty, idle, kept], "is:shipped"), vec![1]);
}
