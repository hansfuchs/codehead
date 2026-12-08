#!/usr/bin/env python3
"""`gh` of the demo world: the pull requests of the account `dev` and the org `acme`, 0 network.

It answers the calls codehead's merge tab makes: the GraphQL queries of the list and of 1 pull
request (`gh api graphql --input -`), the diff, the labels, and the edits (comment, label, review,
merge), which it keeps in `$DEMO_STATE/gh.json`. The diff and the commits of acme/acme#212 come
from the demo repository's branch `fix/stop-the-410-retry-storm`. Every other call: exit 1.
"""

import json
import os
import re
import subprocess
import sys
import time

ME = "dev"
ORGS = ["acme"]
REPO = "/home/dev/projects/acme"
BRANCH = "fix/stop-the-410-retry-storm"
NOW = int(time.time())
STATE = os.path.join(os.environ.get("DEMO_STATE", "/tmp"), "gh.json")

# number, repo, title, author, state, draft, head, review, age of the last activity (s), assignees, requested
PRS = [
    (212, "acme/acme", "fix(webhook): give up on 410, cap the total wait at 30 min", "dev", "OPEN", False, BRANCH, "APPROVED", 260, [], ["jonas"]),
    (207, "acme/acme", "fix(refunds): round half-even per currency", "mira", "OPEN", False, "fix/refund-rounding", "REVIEW_REQUIRED", 2100, [], ["dev"]),
    (209, "acme/acme", "feat(payout): weekly and monthly schedules", "dev", "OPEN", True, "feat/payout-schedules", "", 7500, [], []),
    (88, "acme/checkout-web", "feat(cart): show the refund state per line item", "jonas", "OPEN", False, "feat/refund-state", "CHANGES_REQUESTED", 11400, ["dev"], []),
    (41, "acme/ledger-export", "feat(export): 1 CSV per settlement day", "mira", "OPEN", False, "feat/csv-per-day", "APPROVED", 18600, [], []),
    (86, "acme/checkout-web", "chore(deps): vite 7.2", "renovate", "OPEN", False, "renovate/vite-7.x", "REVIEW_REQUIRED", 90000, [], []),
    (204, "acme/acme", "chore: sqlx 0.8", "dev", "MERGED", False, "chore/sqlx-0.8", "APPROVED", 180000, [], []),
    (198, "acme/acme", "feat(webhook): signed deliveries v2", "jonas", "MERGED", False, "feat/signed-v2", "APPROVED", 350000, [], []),
    (14, "dev/dotfiles", "fish: abbreviations for just", "dev", "OPEN", False, "fish-just", "", 520000, [], []),
    (39, "acme/ledger-export", "fix: the cutoff in the merchant time zone", "dev", "CLOSED", False, "fix/cutoff-tz", "", 700000, [], []),
]
INVOLVED = {("acme/acme", 207), ("acme/checkout-web", 88)}

BODY = """## Why

2026-11-03: a merchant removed its endpoint and answered 410 Gone. acme retried every delivery
for 9 h: 41k requests, 22 min queue lag for all merchants.

## What

- `410` disables the endpoint (`disabled_at`, `disabled_reason`), 0 retries
- `429`, `5xx` and timeouts back off, 30 min in total per delivery
- other `4xx`: give up at once
- migration `0009`: the 2 columns, an index on the live endpoints

## Tests

5 new tests in `tests/webhook_retry.rs`: 410, 5xx + 429, timeouts, other 4xx, the 30 min cap.
"""

LABELS = [("bug", "d73a4a"), ("webhooks", "0e8a16"), ("migration", "fbca04"), ("docs", "0075ca"), ("needs backfill", "b60205")]


def iso(ts):
    return time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime(ts))


def load():
    try:
        with open(STATE) as handle:
            return json.load(handle)
    except (OSError, ValueError):
        return {"comments": {}, "merged": {}, "labels": {}, "approved": {}}


def save(state):
    with open(STATE, "w") as handle:
        json.dump(state, handle)


def key_of(repo, number):
    return f"{repo}/{number}"


def item(row, state):
    number, repo, title, author, status, draft, head, review, age, assignees, requested = row
    merged = state["merged"].get(key_of(repo, number))
    return {
        "number": number, "title": title, "url": f"https://github.com/{repo}/pull/{number}",
        "state": "MERGED" if merged else status, "isDraft": draft, "createdAt": iso(NOW - age - 86400),
        "updatedAt": iso(merged or NOW - age), "headRefName": head, "reviewDecision": review,
        "author": {"login": author}, "repository": {"nameWithOwner": repo},
        "assignees": {"nodes": [{"login": login} for login in assignees]},
        "reviewRequests": {"nodes": [{"requestedReviewer": {"login": login}} for login in requested]},
    }


def search(text, state):
    rows = PRS
    words = text.split()

    for word in words:
        if word == "author:@me":
            rows = [row for row in rows if row[3] == ME]
        elif word == "involves:@me":
            rows = [row for row in rows if row[3] == ME or (row[1], row[0]) in INVOLVED]
        elif word.startswith("user:"):
            rows = [row for row in rows if row[1].split("/")[0] == word[5:]]
        elif word == "is:open":
            rows = [row for row in rows if row[4] == "OPEN"]

    return {"search": {"pageInfo": {"hasNextPage": False, "endCursor": None}, "nodes": [item(row, state) for row in rows]}}


def git(*args):
    return subprocess.run(["git", "-C", REPO, *args], capture_output=True, text=True).stdout


def comment(ident, author, body, age, **more):
    return {"id": f"C_{ident}", "databaseId": ident, "author": {"login": author}, "body": body,
            "createdAt": iso(NOW - age) if age >= 0 else iso(-age), "url": f"https://github.com/acme/acme/pull/212#issuecomment-{ident}",
            "viewerDidAuthor": author == ME, **more}


def check(name, workflow, conclusion, secs, required=True, title=""):
    return {"__typename": "CheckRun", "name": name, "status": "COMPLETED", "conclusion": conclusion,
            "detailsUrl": f"https://github.com/acme/acme/actions/runs/7712{len(name)}", "startedAt": iso(NOW - 3000),
            "completedAt": iso(NOW - 3000 + secs), "isRequired": required, "title": title,
            "checkSuite": {"app": {"name": "GitHub Actions"}, "workflowRun": {"workflow": {"name": workflow}}}}


def featured(state):
    """acme/acme#212: the conversation, the checks, the commits of the demo repository's branch."""
    key = key_of("acme/acme", 212)
    commits = []

    for line in git("log", "--reverse", "--format=%H%x09%h%x09%s%x09%ct", f"origin/main..{BRANCH}").splitlines():
        oid, short, headline, date = line.split("\t")

        commits.append({"commit": {"oid": oid, "abbreviatedOid": short, "messageHeadline": headline, "committedDate": iso(int(date))}})

    overflow = commits[-1]["commit"]["abbreviatedOid"] if commits else "the next commit"
    added = deleted = files = 0

    for line in git("diff", "--numstat", f"origin/main...{BRANCH}").splitlines():
        plus, minus, _ = line.split("\t")
        added, deleted, files = added + int(plus), deleted + int(minus), files + 1

    comments = [comment(3301, "jonas", "Does a merchant that enables the endpoint again get the queued deliveries, or only the new ones?", 1500)]
    comments += [comment(3400 + i, ME, body, -ts) for i, (body, ts) in enumerate(state["comments"].get(key, []))]
    line_thread = {"isResolved": True, "isOutdated": False, "path": "src/webhook/retry.rs", "line": 13, "originalLine": 13, "comments": {"nodes": [
        comment(3210, "mira", "`pow(attempt)` overflows from attempt 32. `checked_pow`, and give up on `None`?", 5200),
        comment(3215, ME, f"Fixed in {overflow}: `checked_pow` + `saturating_mul`, `GiveUp` on `None`. A test covers attempt 40.", 4100),
    ]}}
    labels = [name for name in ["bug", "webhooks"] + state["labels"].get(key, [])]
    merged = state["merged"].get(key)

    return {
        "id": "PR_212", "number": 212, "title": PRS[0][2], "body": BODY, "url": "https://github.com/acme/acme/pull/212",
        "state": "MERGED" if merged else "OPEN", "isDraft": False, "createdAt": iso(NOW - 6900), "mergedAt": iso(merged) if merged else None,
        "closedAt": iso(merged) if merged else None, "author": {"login": ME}, "baseRefName": "main", "headRefName": BRANCH,
        "headRefOid": commits[-1]["commit"]["oid"] if commits else "", "additions": added, "deletions": deleted, "changedFiles": files,
        "mergeable": "MERGEABLE", "mergeStateStatus": "CLEAN", "reviewDecision": "APPROVED", "viewerCanUpdate": True,
        "autoMergeRequest": None, "isMergeQueueEnabled": False, "isInMergeQueue": False, "mergeQueueEntry": None,
        "labels": {"nodes": [{"name": name, "color": color} for name, color in LABELS if name in labels]},
        "reviewRequests": {"nodes": [{"requestedReviewer": {"__typename": "User", "login": "jonas"}}]},
        "latestOpinionatedReviews": {"nodes": [{"author": {"login": "mira"}, "state": "APPROVED"}]},
        "comments": {"nodes": comments},
        "reviews": {"nodes": [comment(3290, "mira", "The overflow fix reads right, the cap holds in the test. Approved.", 2600, state="APPROVED")]},
        "reviewThreads": {"nodes": [line_thread]},
        "commits": {"nodes": commits},
        "last": {"nodes": [{"commit": {"statusCheckRollup": {"contexts": {"nodes": [
            check("test", "ci", "SUCCESS", 134, title="45 tests"),
            check("clippy", "ci", "SUCCESS", 71),
            check("migrations", "ci", "SUCCESS", 48, title="0009 applies on an empty schema"),
            check("deploy preview", "preview", "SKIPPED", 2, required=False),
            {"__typename": "StatusContext", "context": "codecov/patch", "state": "SUCCESS", "targetUrl": "https://codecov.io/gh/acme/acme/pull/212",
             "description": "92.3 % of the diff hit", "isRequired": False},
        ]}}}}]},
    }


def plain(row, state):
    """A pull request of the list without a story: its head data, 1 check."""
    data = item(row, state)
    number, repo, _, author, status, draft, head, review, age, _, requested = row

    data.update({
        "id": f"PR_{number}", "body": "", "mergedAt": iso(NOW - age) if status == "MERGED" else None,
        "closedAt": iso(NOW - age) if status != "OPEN" else None, "baseRefName": "main", "headRefOid": "", "additions": 0, "deletions": 0,
        "changedFiles": 0, "mergeable": "MERGEABLE", "mergeStateStatus": "DRAFT" if draft else "BLOCKED" if review != "APPROVED" else "CLEAN",
        "viewerCanUpdate": author == ME, "autoMergeRequest": None, "isMergeQueueEnabled": False, "isInMergeQueue": False,
        "mergeQueueEntry": None, "labels": {"nodes": []},
        "reviewRequests": {"nodes": [{"requestedReviewer": {"__typename": "User", "login": login}} for login in requested]},
        "latestOpinionatedReviews": {"nodes": []}, "comments": {"nodes": []}, "reviews": {"nodes": []}, "reviewThreads": {"nodes": []},
        "commits": {"nodes": []},
        "last": {"nodes": [{"commit": {"statusCheckRollup": {"contexts": {"nodes": [check("test", "ci", "SUCCESS", 120)]}}}}]},
    })
    return data


def find(repo, number):
    return next((row for row in PRS if row[1] == repo and row[0] == number), None)


def graphql(state):
    request = json.load(sys.stdin)
    query, variables = request["query"], request.get("variables", {})

    if "organizations" in query:
        return {"viewer": {"login": ME, "organizations": {"nodes": [{"login": org} for org in ORGS]}}}

    if "search(" in query:
        return search(variables["q"], state)

    if "dequeuePullRequest" in query:
        return {"dequeuePullRequest": {"clientMutationId": None}}

    aliases = re.findall(r"\b([bp])(\d+):repository\(", query)

    if aliases:
        return batched(query, variables, aliases, state)

    repo = f"{variables.get('o')}/{variables.get('r')}"

    if "pullRequests(" in query:
        return {"repository": {"pullRequests": {"nodes": [{"number": row[0]} for row in PRS if row[1] == repo and row[6] == variables.get("b")]}}}

    row = find(repo, variables.get("n"))

    if row is None:
        print(json.dumps({"errors": [{"message": f"Could not resolve to a PullRequest with the number of {variables.get('n')}."}]}))
        sys.exit(0)

    if "headRefOid" not in query:
        return {"repository": {"pullRequest": {"number": row[0]}}}

    detail = featured(state) if (repo, row[0]) == ("acme/acme", 212) else plain(row, state)

    return {"viewer": {"login": ME}, "repository": {"viewerDefaultMergeMethod": "SQUASH", "autoMergeAllowed": True, "pullRequest": detail}}


def batched(query, variables, aliases, state):
    """1 call, many reads (codehead batches them): `b0:repository(…){pullRequests(headRefName:$b0)…}`
    per checkout branch, `p0:repository(…){pullRequest(number:$n0)…}` per watched PR. Each alias
    gets the answer of its 1-read form; a PR the fake does not know: null, as GitHub answers."""
    out = {"viewer": {"login": ME}}

    for kind, i in aliases:
        repo = f"{variables.get(f'o{i}')}/{variables.get(f'r{i}')}"

        if kind == "b":
            branch = variables.get(f"b{i}")
            nodes = [{"number": row[0]} for row in PRS if row[1] == repo and row[6] == branch]
            out[f"b{i}"] = {"pullRequests": {"nodes": nodes}}

            continue

        row = find(repo, variables.get(f"n{i}"))
        detail = None if row is None else featured(state) if (repo, row[0]) == ("acme/acme", 212) else plain(row, state)
        out[f"p{i}"] = {"pullRequest": detail} if detail else None

    return out


def flag(args, name):
    return args[args.index(name) + 1] if name in args else None


def pr(args, state):
    verb, number, repo = args[0], int(args[1]), flag(args, "-R")
    key = key_of(repo, number)

    if verb == "diff":
        sys.stdout.write(git("diff", f"origin/main...{BRANCH}") if key == "acme/acme/212" else "")
    elif verb == "comment":
        state["comments"].setdefault(key, []).append((sys.stdin.read().strip(), NOW))
    elif verb == "merge" and "--disable-auto" not in args:
        # GitHub answers after the merge commit exists: about 1 s
        time.sleep(1.2)
        state["merged"][key] = NOW
    elif verb == "edit" and flag(args, "--add-label"):
        state["labels"].setdefault(key, []).append(flag(args, "--add-label"))
    elif verb == "edit" and flag(args, "--remove-label"):
        state["labels"][key] = [name for name in state["labels"].get(key, []) if name != flag(args, "--remove-label")]

    save(state)


def api(args, state):
    if args[0] == "graphql":
        print(json.dumps({"data": graphql(state)}))
    elif args[0] == "user/orgs":
        print("\n".join(ORGS))
    elif "/commits/" in args[0]:
        sys.stdout.write(git("show", "--format=", args[0].rsplit("/", 1)[1]))
    elif "-X" not in args:
        sys.exit("fake gh: 0 such path")


def main():
    args = sys.argv[1:]
    state = load()

    if args[:1] == ["--version"]:
        print("gh version 2.83.0 (2026-11-04)")
    elif args[:2] == ["auth", "status"]:
        print(f"github.com\n  ✓ Logged in to github.com account {ME} (keyring)")
    elif args[:1] == ["api"]:
        api(args[1:], state)
    elif args[:2] == ["label", "list"]:
        print(json.dumps([{"name": name, "color": color} for name, color in LABELS]))
    elif args[:1] == ["pr"] and len(args) > 2 and args[2].isdigit():
        pr(args[1:], state)
    else:
        sys.exit(f"fake gh: 0 answer for {' '.join(args[:3])}")


if __name__ == "__main__":
    main()
