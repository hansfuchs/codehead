---
title: Review
description: The changes view, the comments, the reviewer, the ship steps. Done means read.
---

Agents write fast. The changes view (`F2`, `alt+2`) makes the reading fast too: the diff sorted
by gravity, comments on the exact line, a file marked read when you read it. From 160 columns it
sits left of the chat, so you read while the agents work.

## Sorted by gravity

The branch's changes against its base (merge-base with `origin/<default>`), 1 box per file. A
classifier agent (setting `classify`) sorts the files into levels: **critical** (security,
money, important business logic), **high**, **medium**, **low**. It groups the files that do 1
thing, with a title and a why per group. Inside a level, the review order: schema / API, logic,
config, UI, docs, tests, generated (folded to 1 line). Without the classifier: path rules.

Side by side from 170 columns, unified below (`w` switches).

## Done means read

`v` marks a file reviewed: its box folds. If an agent touches it again, the box opens and shows
`updated`. The summary row counts what you read: `1/5 reviewed`. Marks live in
`threads/<id>/review.json`, per hash of the file's diff.

## Comments on the line

Select lines (`space`, click, drag) and press `c`: a comment on those lines, as on GitHub. Each
comment has an id (`c3`), an author and a state (open, resolved).

- `ctrl+enter` sends the open comments as 1 message to the lead: `id [severity] file:line by author: text`.
- `space` on a comment picks it for the next prompt only: "work on c3".
- Agents resolve the comments they addressed, with a note (MCP tool `review`, op resolve). A
  reviewer re-opens a comment whose fix does not hold.
- `v` resolves the comment under the cursor; `d d` deletes it.
- The panel (`tab` from the review) lists the comments, open by severity, then resolved.

## The reviewer

`V` sends the diff to a reviewer (setting `review`, default: the default agent's harness, see
[models](/docs/concepts/models/)): read-only tools in the worktree, findings back as structured
output. Each finding shows under its line
(`⚠ severity · title`). `c` takes a finding into your comment batch, `d d` dismisses it.

## The evidence ledger

codehead runs the checks itself; an agent's "tests pass" counts for 0.

- Commands: `.codehead/checks.toml` (git-tracked), 1 per kind: `test`, `lint`, `types`,
  `format`. codehead finds candidates in the justfile, Makefile, `package.json`, CI workflows,
  `Cargo.toml`, `pyproject.toml`, `go.mod`; the lead confirms them once (`thread` op `checks`).
- Runs: after each agent turn that changed files, in the background at the lowest priority;
  on the base once per base commit, in 1 base worktree per repo.
- Scanners, 0 config: gitleaks on the lines the branch adds; osv-scanner when a lockfile changes
  (only vulnerabilities the base lacks count). Missing tool: the check shows `–`.
- The summary row: `tests ✓ 412 (+3) · lint ✓ · types – · secrets ✓ · deps –`. A file with
  findings of a red check shows `✗n` in its head.
- Red checks go to the agents with their next message (their failures only, once per change).
- The reviewer (`V`) gets the ledger: it judges what a linter cannot.

### Ship gate

Push, PR, merge and ship ask first when anything is open: a red or stale check, unconfirmed
checks, unread files, source changed with 0 test change. `y` ships anyway; the override goes
into the ledger and the PR body (`Shipped with an override by owner: …`).

## Lines, not files

- `s` stages only the selected lines; `a` / `u` stage or unstage a file or a hunk.
- `p` stashes the selected lines out of the worktree. The agent that wrote them names the
  entry; `↺` has the agent put them back at their place.
- `m` opens the commit message: `ctrl+g` drafts it from the staged diff.
- `ctrl+.` → uncommit in the panel uncommits unpushed commits: the files stay, the messages go
  back into the commit box.

## Ship

`ctrl+.` in the panel opens its actions right of it; under **ship**: only the steps valid now,
each with its state. Push, rebase on the
base, push and open the pull request, merge when the checks pass. A failed CI run sends its log
to the agents. The merge view (`F3`) then shows the pull request: checks, comments, labels,
merge.

Every key: [keys → changes view](/docs/reference/keys/#changes-view).
