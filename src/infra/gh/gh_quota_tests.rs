use super::*;
use serde_json::json;

#[test]
fn a_query_asks_for_the_quota_a_mutation_does_not() {
    assert_eq!(
        with_rate_limit("query($q:String!){search(query:$q){issueCount}}"),
        "query($q:String!){rateLimit{cost remaining limit resetAt} search(query:$q){issueCount}}"
    );
    assert_eq!(
        with_rate_limit("query{viewer{login}}"),
        "query{rateLimit{cost remaining limit resetAt} viewer{login}}"
    );
    assert_eq!(
        with_rate_limit("mutation($id:ID!){x(id:$id){y}}"),
        "mutation($id:ID!){x(id:$id){y}}"
    );
}

#[test]
fn a_low_quota_stretches_the_polls() {
    let left = |remaining: u64| {
        Some(Quota {
            remaining,
            limit: 5000,
            reset: 0,
        })
    };

    assert_eq!(factor(None), 1);
    assert_eq!(factor(left(5000)), 1);
    assert_eq!(factor(left(1500)), 1);
    assert_eq!(factor(left(1000)), 4);
    assert_eq!(factor(left(100)), 20);
}

#[test]
fn an_answer_reports_its_cost() {
    // a reset in the past: the quota kept is over at once (0 stretch for other tests)
    let data = json!({"rateLimit": {"cost": 3, "remaining": 4000, "limit": 5000, "resetAt": "2000-01-01T00:00:00Z"}});

    let cost = note(&data);

    assert_eq!(cost, Some(3));
    assert_eq!(note(&json!({})), None);
}

#[test]
fn the_log_names_a_query_by_its_1st_field() {
    let query = with_rate_limit("query($q:String!){search(query:$q){issueCount}}");

    let label = query_label(&query);

    assert_eq!(label, "graphql search(query:$q){issueCount}}");
}
