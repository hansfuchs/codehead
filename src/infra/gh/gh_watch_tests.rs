use super::*;
use crate::infra::gh::Verdict;

#[test]
fn the_watch_reads_each_pr_under_its_own_alias() {
    let query = watch_query(2);

    assert!(
        query.starts_with(
            "query($o0:String!,$r0:String!,$n0:Int!,$o1:String!,$r1:String!,$n1:Int!){viewer{login} p0:repository(owner:$o0,name:$r0){pullRequest(number:$n0){number state"
        ),
        "{query}"
    );
    assert!(
        query.contains("p1:repository(owner:$o1,name:$r1){pullRequest(number:$n1){"),
        "{query}"
    );
}

#[test]
fn a_pr_github_did_not_return_is_an_error_the_others_read() {
    let chunk = [PrRef::new("a/b", 1), PrRef::new("a/b", 2)];
    let data = json!({
        "viewer": {"login": "me"},
        "p0": {"pullRequest": {
            "number": 1, "state": "OPEN", "mergeable": "CONFLICTING", "headRefOid": "abc",
            "last": {"nodes": [{"commit": {"statusCheckRollup": {"contexts": {"nodes": [
                {"__typename": "CheckRun", "name": "test", "status": "COMPLETED", "conclusion": "FAILURE"}
            ]}}}}]},
            "reviewThreads": {"nodes": [{"comments": {"nodes": [
                {"databaseId": 5, "author": {"login": "bob"}, "body": "fix", "createdAt": "2026-11-19T19:00:41Z", "viewerDidAuthor": false}
            ]}}]}
        }},
        "p1": null,
    });

    let read = parse_watch(&chunk, &data);

    let pr = read[0].1.as_ref().unwrap();

    assert!(pr.conflicts());
    assert_eq!((pr.head_oid.as_str(), pr.viewer.as_str()), ("abc", "me"));
    assert_eq!(
        pr.checks
            .iter()
            .map(|check| (check.name.as_str(), check.verdict))
            .collect::<Vec<_>>(),
        [("test", Verdict::Fail)]
    );
    assert_eq!(pr.threads[0].root.author, "bob");
    assert_eq!(read[1].1, Err("b#2: 0 such pull request".to_string()));
}
