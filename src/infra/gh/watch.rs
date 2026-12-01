//! The PRs the threads remember, for the notification pass: state, conflicts, failed checks, the
//! latest comments. 1 light GraphQL call per `CHUNK` PRs (aliases `p<i>`), not 1 full read
//! (`fetch`) per PR: ~8x fewer points, 20x fewer gh processes.

use std::collections::HashMap;

use super::requests::graphql_rows;
use super::{COMMENT, Pr, PrRef, Value, json, parse_detail};

/// PRs per call.
const CHUNK: usize = 20;

/// The fields of 1 PR: what `report_pull_request` and the landed state read.
fn fields() -> String {
    format!(
        "number state isDraft baseRefName headRefName headRefOid mergeable mergeStateStatus \
comments(last:5){{nodes{{{COMMENT}}}}} reviews(last:5){{nodes{{{COMMENT} state}}}} \
reviewThreads(last:20){{nodes{{comments(last:3){{nodes{{{COMMENT}}}}}}}}} \
last:commits(last:1){{nodes{{commit{{statusCheckRollup{{contexts(first:100){{nodes{{__typename \
... on CheckRun{{name status conclusion}} ... on StatusContext{{context state}}}}}}}}}}}}}}"
    )
}

/// 1 query for COUNT PRs: `p<i>` for the PR in `$o<i>` / `$r<i>` / `$n<i>`.
pub(super) fn watch_query(count: usize) -> String {
    let fields = fields();
    let params: Vec<String> = (0..count)
        .map(|i| format!("$o{i}:String!,$r{i}:String!,$n{i}:Int!"))
        .collect();
    let prs: Vec<String> = (0..count)
        .map(|i| format!("p{i}:repository(owner:$o{i},name:$r{i}){{pullRequest(number:$n{i}){{{fields}}}}} "))
        .collect();

    format!("query({}){{viewer{{login}} {}}}", params.join(","), prs.concat())
}

/// Each PR of CHUNK from DATA (the answer of `watch_query`). A PR GitHub did not return (0
/// access, deleted): Err.
pub(super) fn parse_watch(chunk: &[PrRef], data: &Value) -> Vec<(PrRef, Result<Pr, String>)> {
    chunk
        .iter()
        .enumerate()
        .map(|(i, pr)| {
            let one = json!({"viewer": data["viewer"], "repository": data[format!("p{i}").as_str()]});
            let read = parse_detail(pr, &one).ok_or_else(|| format!("{}: 0 such pull request", pr.label()));

            (pr.clone(), read)
        })
        .collect()
}

fn read_chunk(chunk: &[PrRef]) -> Vec<(PrRef, Result<Pr, String>)> {
    let rows = chunk
        .iter()
        .map(|pr| {
            let (owner, name) = pr.owner_name();

            vec![json!(owner), json!(name), json!(pr.number)]
        })
        .collect();

    match graphql_rows(&watch_query(chunk.len()), &["o", "r", "n"], rows) {
        Ok(data) => parse_watch(chunk, &data),
        Err(error) => failed(chunk, &error),
    }
}

/// Every PR of CHUNK unread: ERROR.
fn failed(chunk: &[PrRef], error: &str) -> Vec<(PrRef, Result<Pr, String>)> {
    chunk.iter().map(|pr| (pr.clone(), Err(error.to_string()))).collect()
}

/// PRS read for the notification pass: the chunks side by side. A PR not read: Err (the pass
/// keeps what it knew).
pub(crate) fn watch(prs: &[PrRef]) -> HashMap<PrRef, Result<Pr, String>> {
    if let Some(repo) = crate::infra::tutorial::active() {
        return prs
            .iter()
            .map(|pr| (pr.clone(), Ok(crate::infra::tutorial::mock_pr(pr, &repo))))
            .collect();
    }

    std::thread::scope(|scope| {
        let running: Vec<_> = prs
            .chunks(CHUNK)
            .map(|chunk| (chunk, scope.spawn(move || read_chunk(chunk))))
            .collect();

        running
            .into_iter()
            .flat_map(|(chunk, read)| read.join().unwrap_or_else(|_| failed(chunk, "gh: read crashed")))
            .collect()
    })
}

#[cfg(test)]
#[path = "gh_watch_tests.rs"]
mod tests;
