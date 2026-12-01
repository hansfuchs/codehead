use super::{COMMENT, Command, Kind, Label, Op, Pr, PrRef, Value, json, nodes, parse_detail, quota};

/// A gh call's deadline.
const GH_MAX: std::time::Duration = std::time::Duration::from_secs(120);

/// Forge and tracker calls (`gh`, `glab`, `curl`) are off in tests, unless `$CODEHEAD_GH_LIVE`.
pub(crate) fn test_offline() -> bool {
    cfg!(test) && std::env::var_os("CODEHEAD_GH_LIVE").is_none()
}

/// gh ARGS (STDIN piped in), its stdout. Err: why it failed.
pub(super) fn gh(args: &[&str], stdin: Option<&str>) -> Result<String, String> {
    in_dir(None, args, stdin)
}

/// `gh` ARGS in DIR (None: here), STDIN piped in: its stdout. Err: why it failed. 0 call in tests
/// or the setup tutorial (its mock PR); 0 stalled GitHub holds a worker for good. 1 line in the
/// gh log.
pub(crate) fn in_dir(dir: Option<&std::path::Path>, args: &[&str], stdin: Option<&str>) -> Result<String, String> {
    let started = std::time::Instant::now();
    let out = call(dir, args, stdin);
    let what: String = args.iter().take(4).copied().collect::<Vec<_>>().join(" ");

    quota::log(&what, started.elapsed(), out.is_ok(), None);

    out
}

fn call(dir: Option<&std::path::Path>, args: &[&str], stdin: Option<&str>) -> Result<String, String> {
    finished(dir, args, stdin)?.text("gh", GH_MAX)
}

fn finished(
    dir: Option<&std::path::Path>,
    args: &[&str],
    stdin: Option<&str>,
) -> Result<crate::infra::process::Finished, String> {
    if test_offline() {
        return Err("gh: 0 calls in tests".into());
    }

    if crate::infra::tutorial::active().is_some() {
        return Err("tutorial: 0 GitHub calls".into());
    }

    let mut command = Command::new("gh");

    command.args(args);

    if let Some(dir) = dir {
        command.current_dir(dir);
    }

    crate::infra::process::run(command, stdin.map(str::as_bytes), GH_MAX).map_err(|error| format!("gh: {error}"))
}

/// QUERY with VARS: its `data`. The answer's quota is kept (`quota`), the call logged with its
/// cost.
pub(super) fn graphql(query: &str, vars: &[(&str, Value)]) -> Result<Value, String> {
    graphql_logged(query, vars, false)
}

/// `graphql`, but an answer with errors next to its data (1 alias of many failed: 0 access, 0
/// such PR) keeps the data: the failed aliases are null.
pub(super) fn graphql_partial(query: &str, vars: &[(&str, Value)]) -> Result<Value, String> {
    graphql_logged(query, vars, true)
}

/// 1 query for many reads (`graphql_partial`): row i's values as `$<prefix><i>` (PREFIXES[j]
/// for ROWS[i][j]). A gateway error (`transient`): 1 more try.
pub(super) fn graphql_rows(query: &str, prefixes: &[&str], rows: Vec<Vec<Value>>) -> Result<Value, String> {
    let named: Vec<(String, Value)> = rows
        .into_iter()
        .enumerate()
        .flat_map(|(i, row)| {
            prefixes
                .iter()
                .zip(row)
                .map(move |(prefix, value)| (format!("{prefix}{i}"), value))
        })
        .collect();

    let vars: Vec<(&str, Value)> = named
        .iter()
        .map(|(name, value)| (name.as_str(), value.clone()))
        .collect();

    match graphql_partial(query, &vars) {
        Err(error) if super::list::transient(&error) => graphql_partial(query, &vars),
        read => read,
    }
}

fn graphql_logged(query: &str, vars: &[(&str, Value)], partial: bool) -> Result<Value, String> {
    let started = std::time::Instant::now();
    let read = graphql_call(&quota::with_rate_limit(query), vars, partial);
    let cost = read.as_ref().ok().and_then(quota::note);

    quota::log(&quota::query_label(query), started.elapsed(), read.is_ok(), cost);

    read
}

fn graphql_call(query: &str, vars: &[(&str, Value)], partial: bool) -> Result<Value, String> {
    let body = json!({"query": query, "variables": vars.iter().map(|(key, value)| (key.to_string(), value.clone())).collect::<serde_json::Map<_, _>>()});
    let done = finished(None, &["api", "graphql", "--input", "-"], Some(&body.to_string()))?;

    let out = match done.text("gh", GH_MAX) {
        Ok(out) => out,
        // gh exits 1 on a GraphQL error: the answer, its data too, still on stdout
        Err(_) if partial && !done.stdout.is_empty() => String::from_utf8_lossy(&done.stdout).into_owned(),
        Err(error) => return Err(error),
    };

    let value: Value = serde_json::from_str(&out).map_err(|error| format!("gh: {error}"))?;

    if partial && value["data"].is_object() {
        return Ok(value["data"].clone());
    }

    if let Some(first) = value["errors"].as_array().and_then(|errors| errors.first()) {
        return Err(first["message"].as_str().unwrap_or("GraphQL error").to_string());
    }

    Ok(value["data"].clone())
}

pub(super) fn detail_query() -> String {
    format!(
        "query($o:String!,$r:String!,$n:Int!){{viewer{{login}} repository(owner:$o,name:$r){{viewerDefaultMergeMethod autoMergeAllowed pullRequest(number:$n){{
id number title body url state isDraft createdAt mergedAt closedAt author{{login}} baseRefName headRefName headRefOid additions deletions changedFiles
mergeable mergeStateStatus reviewDecision viewerCanUpdate autoMergeRequest{{mergeMethod}}
isMergeQueueEnabled isInMergeQueue mergeQueueEntry{{position state estimatedTimeToMerge}}
labels(first:50){{nodes{{name color}}}}
reviewRequests(first:20){{nodes{{requestedReviewer{{__typename ... on User{{login}} ... on Team{{name}} ... on Bot{{login}}}}}}}}
latestOpinionatedReviews(first:20){{nodes{{author{{login}} state}}}}
comments(last:100){{nodes{{{COMMENT}}}}}
reviews(last:50){{nodes{{{COMMENT} state}}}}
reviewThreads(first:100){{nodes{{isResolved isOutdated path line originalLine hunk:comments(first:1){{nodes{{diffHunk}}}} comments(first:50){{nodes{{{COMMENT}}}}}}}}}
commits(last:100){{nodes{{commit{{oid abbreviatedOid messageHeadline committedDate}}}}}}
last:commits(last:1){{nodes{{commit{{statusCheckRollup{{contexts(first:100){{nodes{{__typename
... on CheckRun{{name status conclusion detailsUrl startedAt completedAt isRequired(pullRequestNumber:$n) title checkSuite{{app{{name}} workflowRun{{workflow{{name}}}}}}}}
... on StatusContext{{context state targetUrl description isRequired(pullRequestNumber:$n)}}
}}}}}}}}}}}}}}}}}}"
    )
}

/// Everything of PR R (1 GraphQL call).
pub(crate) fn fetch(pr: &PrRef) -> Result<Pr, String> {
    if let Some(repo) = crate::infra::tutorial::active() {
        return Ok(crate::infra::tutorial::mock_pr(pr, &repo));
    }

    let (owner, name) = pr.owner_name();
    let data = graphql(
        &detail_query(),
        &[("o", json!(owner)), ("r", json!(name)), ("n", json!(pr.number))],
    )?;

    parse_detail(pr, &data).ok_or_else(|| format!("{}: 0 such pull request", pr.label()))
}

/// The PRs of each (REPO, BRANCH) as head, every state: 1 call for all (aliases `b<i>`). A head
/// GitHub did not answer (0 such repo, 0 access): 0 PRs. Err: 0 answer.
pub(crate) fn for_branches(heads: &[(String, String)]) -> Result<Vec<Vec<u64>>, String> {
    if heads.is_empty() {
        return Ok(Vec::new());
    }

    let params: Vec<String> = (0..heads.len())
        .map(|i| format!("$o{i}:String!,$r{i}:String!,$b{i}:String!"))
        .collect();
    let reads: Vec<String> = (0..heads.len())
        .map(|i| format!("b{i}:repository(owner:$o{i},name:$r{i}){{pullRequests(headRefName:$b{i},first:10,orderBy:{{field:CREATED_AT,direction:DESC}}){{nodes{{number}}}}}} "))
        .collect();

    let rows = heads
        .iter()
        .map(|(repo, branch)| {
            let (owner, name) = repo.split_once('/').unwrap_or(("", repo));

            vec![json!(owner), json!(name), json!(branch)]
        })
        .collect();

    let data = graphql_rows(
        &format!("query({}){{{}}}", params.join(","), reads.concat()),
        &["o", "r", "b"],
        rows,
    )?;

    Ok((0..heads.len())
        .map(|i| {
            nodes(&data[format!("b{i}").as_str()]["pullRequests"])
                .filter_map(|node| node["number"].as_u64())
                .collect()
        })
        .collect())
}

/// PR is on GitHub (false: 0 such repo or number, or 0 access to it). Err: 0 answer.
pub(crate) fn exists(pr: &PrRef) -> Result<bool, String> {
    let (owner, name) = pr.repo.split_once('/').ok_or("0 owner")?;
    let query = "query($o:String!,$r:String!,$n:Int!){repository(owner:$o,name:$r){pullRequest(number:$n){number}}}";

    match graphql(
        query,
        &[("o", json!(owner)), ("r", json!(name)), ("n", json!(pr.number))],
    ) {
        Ok(data) => Ok(data["repository"]["pullRequest"]["number"].is_u64()),
        Err(error) if error.contains("Could not resolve") => Ok(false),
        Err(error) => Err(error),
    }
}

/// The labels of REPO.
pub(crate) fn labels(repo: &str) -> Result<Vec<Label>, String> {
    if crate::infra::tutorial::active().is_some() {
        return Ok(vec![
            Label {
                name: "docs".into(),
                color: "0075ca".into(),
            },
            Label {
                name: "crew".into(),
                color: "7057ff".into(),
            },
        ]);
    }

    let out = gh(
        &["label", "list", "-R", repo, "--limit", "500", "--json", "name,color"],
        None,
    )?;
    let value: Value = serde_json::from_str(&out).map_err(|error| error.to_string())?;

    Ok(value
        .as_array()
        .into_iter()
        .flatten()
        .map(|label| Label {
            name: label["name"].as_str().unwrap_or_default().into(),
            color: label["color"].as_str().unwrap_or_default().into(),
        })
        .collect())
}

/// The diff of R: COMMIT's own, else the whole PR against the merge base.
pub(crate) fn diff(pr: &PrRef, commit: Option<&str>) -> Result<String, String> {
    if let Some(repo) = crate::infra::tutorial::active() {
        return Ok(crate::infra::tutorial::mock_diff(&repo, commit));
    }

    match commit {
        Some(sha) => gh(
            &[
                "api",
                &format!("repos/{}/commits/{sha}", pr.repo),
                "-H",
                "Accept: application/vnd.github.diff",
            ],
            None,
        ),
        None => gh(&["pr", "diff", &pr.number.to_string(), "-R", &pr.repo], None),
    }
}

/// Run OP on R.
pub(crate) fn run(pr: &PrRef, op: &Op) -> Result<(), String> {
    if let Some(repo) = crate::infra::tutorial::active() {
        return crate::infra::tutorial::mock_run(&repo, op);
    }

    let number = pr.number.to_string();

    match op {
        Op::Title(title) => pr_command(pr, &["edit", &number, "--title", title], None),
        Op::Body(body) => pr_command(pr, &["edit", &number, "--body-file", "-"], Some(body)),
        Op::Close => pr_command(pr, &["close", &number], None),
        Op::Reopen => pr_command(pr, &["reopen", &number], None),
        Op::Ready => pr_command(pr, &["ready", &number], None),
        Op::Draft => pr_command(pr, &["ready", &number, "--undo"], None),
        Op::AddLabel(label) => pr_command(pr, &["edit", &number, "--add-label", label], None),
        Op::RemoveLabel(label) => pr_command(pr, &["edit", &number, "--remove-label", label], None),
        Op::Comment(comment) => pr_command(pr, &["comment", &number, "--body-file", "-"], Some(comment)),
        Op::Reply(id, body) => api_command(
            "POST",
            &(format!("repos/{}/pulls/{number}/comments/{id}/replies", pr.repo)),
            Some(json!({"body": body})),
        ),
        Op::Edit(Kind::Issue, id, body) => api_command(
            "PATCH",
            &(format!("repos/{}/issues/comments/{id}", pr.repo)),
            Some(json!({"body": body})),
        ),
        Op::Edit(Kind::Line, id, body) => api_command(
            "PATCH",
            &(format!("repos/{}/pulls/comments/{id}", pr.repo)),
            Some(json!({"body": body})),
        ),
        Op::Edit(Kind::Review, id, body) => api_command(
            "PUT",
            &(format!("repos/{}/pulls/{number}/reviews/{id}", pr.repo)),
            Some(json!({"body": body})),
        ),
        Op::Delete(Kind::Issue, id) => {
            api_command("DELETE", &(format!("repos/{}/issues/comments/{id}", pr.repo)), None)
        }
        Op::Delete(Kind::Line, id) => api_command("DELETE", &(format!("repos/{}/pulls/comments/{id}", pr.repo)), None),
        Op::Delete(Kind::Review, _) => Err("a review body cannot be deleted: edit it".into()),
        Op::Merge(method, auto) => merge_pr(pr, &number, method, *auto),
        Op::DisableAuto => pr_command(pr, &["merge", &number, "--disable-auto"], None),
        Op::Dequeue(id) => graphql(
            "mutation($id:ID!){dequeuePullRequest(input:{id:$id}){clientMutationId}}",
            &[("id", json!(id))],
        )
        .map(|_| ()),
        Op::Approve => pr_command(pr, &["review", &number, "--approve"], None),
        Op::RequestChanges(body) => pr_command(
            pr,
            &["review", &number, "--request-changes", "--body-file", "-"],
            Some(body),
        ),
    }
}

/// Quote BODY as a markdown reply to AUTHOR.
pub(crate) fn quote(author: &str, body: &str) -> String {
    let quoted: Vec<String> = body
        .lines()
        .map(|line| {
            if line.is_empty() {
                ">".to_string()
            } else {
                format!("> {line}")
            }
        })
        .collect();

    format!("@{author} wrote:\n{}\n\n", quoted.join("\n"))
}

fn pr_command(reference: &PrRef, args: &[&str], stdin: Option<&str>) -> Result<(), String> {
    let mut command = vec!["pr"];

    command.extend_from_slice(args);
    command.extend(["-R", reference.repo.as_str()]);
    gh(&command, stdin).map(|_| ())
}
fn api_command(method: &str, path: &str, body: Option<Value>) -> Result<(), String> {
    let mut command = vec!["api", "-X", method, path];
    let text = body.map(|value| value.to_string());

    if text.is_some() {
        command.extend(["--input", "-"]);
    }

    gh(&command, text.as_deref()).map(|_| ())
}

fn merge_pr(pr: &PrRef, number: &str, method: &str, auto: bool) -> Result<(), String> {
    let flag = match method {
        "SQUASH" => "--squash",
        "REBASE" => "--rebase",
        _ => "--merge",
    };

    let mut args = vec!["merge", number, flag];

    if auto {
        args.push("--auto");
    }

    pr_command(pr, &args, None)
}
