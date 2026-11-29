use serde_json::json;

use super::*;

#[test]
fn merge_requests_parse_into_list_items() {
    let found = json!([
        {"iid": 12, "title": "Add X", "state": "opened", "draft": true, "web_url": "https://gitlab.com/acme/web/app/-/merge_requests/12",
         "created_at": "2026-01-01T00:00:00.000Z", "updated_at": "2026-01-01T01:00:00.000Z", "source_branch": "feat/x",
         "author": {"username": "kit"}, "assignees": [{"username": "me"}], "reviewers": [{"username": "hal"}],
         "references": {"full": "acme/web/app!12"}},
        {"iid": 13, "state": "locked", "references": {"full": "acme/api!13"}},
        {"title": "0 iid"}
    ]);

    let items = parse_items(&found);

    assert_eq!(items.len(), 2);
    assert_eq!(
        (
            items[0].pr.repo.as_str(),
            items[0].pr.number,
            items[0].state,
            items[0].provider
        ),
        ("acme/web/app", 12, State::Draft, Provider::GitLab)
    );
    assert_eq!(items[0].updated - items[0].created, 3600);
    assert_eq!(
        (items[0].author.as_str(), &items[0].assignees, &items[0].requested),
        ("kit", &vec!["me".to_string()], &vec!["hal".to_string()])
    );
    assert_eq!(items[1].state, State::Closed);
}

#[test]
fn glab_makes_0_calls_in_tests() {
    assert!(!connected());
    assert!(listing().is_err());
}
