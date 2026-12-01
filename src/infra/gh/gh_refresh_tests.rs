use super::*;
use crate::infra::gh::{PrRef, iso};

fn node(number: u64, title: &str) -> Value {
    json!({"number": number, "title": title, "state": "OPEN", "repository": {"nameWithOwner": "a/b"}})
}

fn base(now: u64) -> Listing {
    Listing {
        items: parse_items(&json!({"nodes": [node(1, "old")]})),
        me: vec!["me".into()],
        read_at: now - 60,
        full_at: now - 60,
        ..Listing::default()
    }
}

#[test]
fn unix_seconds_turn_into_iso_and_back() {
    let at = iso("2026-11-19T19:00:41Z");

    let text = iso_of(at);

    assert_eq!(text, "2026-11-19T19:00:41Z");
    assert_eq!(iso_of(0), "1970-01-01T00:00:00Z");
    assert_eq!(iso(&iso_of(951_782_400)), 951_782_400);
}

#[test]
fn a_refresh_asks_each_space_for_the_prs_updated_since() {
    let found = recent_searches("me", &["acme".to_string()], "2026-11-19T19:00:41Z");

    assert_eq!(
        found,
        [
            ("involves:@me is:pr updated:>=2026-11-19T19:00:41Z".to_string(), true),
            ("user:me is:pr updated:>=2026-11-19T19:00:41Z".to_string(), false),
            ("user:acme is:pr updated:>=2026-11-19T19:00:41Z".to_string(), false),
        ]
    );
}

#[test]
fn a_refresh_is_1_query_with_1_alias_per_search() {
    let query = recent_query(2);

    assert!(
        query.starts_with("query($q0:String!,$q1:String!){s0:search(query:$q0,type:ISSUE,first:25){issueCount"),
        "{query}"
    );
    assert!(query.contains("s1:search(query:$q1,"), "{query}");
}

#[test]
fn a_refresh_renews_known_prs_and_adds_new_ones() {
    let now = 2_000_000_000;
    let searches = recent_searches("me", &[], "x");
    let data = json!({
        "s0": {"issueCount": 1, "nodes": [node(1, "new")]},
        "s1": {"issueCount": 1, "nodes": [node(2, "other")]},
    });

    let read = merged(&base(now), &data, &searches, now).unwrap();

    let rows: Vec<(u64, &str, bool)> = read
        .items
        .iter()
        .map(|item| (item.pr.number, item.title.as_str(), item.involved))
        .collect();

    assert_eq!(rows, [(1, "new", true), (2, "other", false)]);
    assert_eq!(read.read_at, now);
    assert_eq!(read.items[0].pr, PrRef::new("a/b", 1));
}

#[test]
fn more_changes_than_1_page_ask_for_a_full_read() {
    let now = 2_000_000_000;
    let searches = recent_searches("me", &[], "x");
    let data = json!({"s0": {"issueCount": 26, "nodes": []}, "s1": {"issueCount": 0, "nodes": []}});

    let read = merged(&base(now), &data, &searches, now);

    assert_eq!(read, None);
}

#[test]
fn only_a_recent_full_read_gets_refreshed() {
    let now = 2_000_000_000;

    let old = Listing {
        full_at: now - FULL_EVERY,
        ..base(now)
    };
    let failed = Listing {
        full_at: 0,
        ..base(now)
    };
    let anonymous = Listing {
        me: Vec::new(),
        ..base(now)
    };

    assert!(refreshable(&base(now), now));
    assert!(!refreshable(&old, now));
    assert!(!refreshable(&failed, now));
    assert!(!refreshable(&anonymous, now));
}

#[test]
fn a_renewed_pr_stays_involved() {
    let mut items = parse_items(&json!({"nodes": [node(1, "old")]}));

    items[0].involved = true;

    renew(&mut items, parse_items(&json!({"nodes": [node(1, "new")]})), false);

    assert_eq!(
        (items.len(), items[0].title.as_str(), items[0].involved),
        (1, "new", true)
    );
}

#[test]
fn a_full_read_with_a_failed_search_gets_the_next_full_read_soon() {
    let now = 2_000_000_000;

    let clean = full_at(true, now);
    let failed = full_at(false, now);

    let base_at = |full_at: u64| Listing { full_at, ..base(now) };

    assert_eq!(clean, now);
    assert!(refreshable(&base_at(failed), now));
    assert!(refreshable(&base_at(failed), now + RETRY_FULL - 1));
    assert!(!refreshable(&base_at(failed), now + RETRY_FULL));
}
