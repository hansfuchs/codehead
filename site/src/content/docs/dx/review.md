---
title: Review
description: The changes view, the comments, the reviewer, the checks codehead runs, the ship steps.
---

The changes view (`F2`, `alt+2`) shows the diff sorted by risk, comments on the exact line and
the files you marked read. From 160 columns it
sits left of the chat, so you read while the agents work.

<figure class="shot">
<a href="/shots/docs-review.webp"><img src="/shots/docs-review.webp" width="1139" height="956" loading="lazy" decoding="async" alt="The changes view: files by risk on the left, the diff with a comment on 2 lines on the right"></a>
</figure>

## Sorted by risk

The branch's changes against its base (merge-base with `origin/<default>`), 1 box per file. A
classifier agent (setting `classify`) sorts the files into levels: **critical** (security,
money, important business logic), **high**, **medium**, **low**. It groups the files that do 1
thing, with a title and a why per group. Inside a level, the review order: schema / API, logic,
config, UI, docs, tests, generated (folded to 1 line). Without the classifier: path rules.

Side by side from 170 columns, unified below (`ctrl+.` → `w` switches).

## Read marks

`v` marks a file reviewed: its box folds. If an agent touches it again, the box opens and shows
`updated`. The summary row counts what you read: `1/5 reviewed`. Marks live in
`threads/<id>/review.json`, per hash of the file's diff.

## Comments on the line

Select lines (`space`) and press `c`: a comment on those lines, as on GitHub. Each
comment has an id (`c3`), an author and a state (open, resolved).

- `ctrl+enter` sends the open comments as 1 message to the lead: `id [severity] file:line by author: text`.
- `space` on a comment picks it for the next prompt only: "work on c3".
- Agents resolve the comments they addressed, with a note (MCP tool `review`, op resolve). A
  reviewer re-opens a comment whose fix does not hold.
- `v` resolves the comment under the cursor; `d d` deletes it.
- The panel (`←` from the review) lists the comments, open by severity, then resolved.

## Edit a line yourself

`e` opens the file at the line under the cursor in the [code tab](/docs/dx/code-tab/), or in
[your IDE](/docs/guides/ide/). Before its next turn, the agent hears what you changed.

## The reviewer

`ctrl+.` → `V` sends the uncommitted diff to a reviewer (setting `review`, default: the lead agent's harness, else the 1st installed one, see
[models](/docs/concepts/models/)): read-only tools in the worktree, findings back as structured
output. Each finding shows under its line
(`⚠ severity · title`). `c` takes a finding into your comment batch, `d d` dismisses it.

## The evidence ledger

codehead runs the checks itself. It takes the result from the exit code of each check.

- Commands: `.codehead/checks.toml` (git-tracked), 1 per kind: `test`, `lint`, `types`,
  `format`. codehead finds candidates in the justfile, Makefile, `package.json`, CI workflows,
  `Cargo.toml`, `pyproject.toml`, `go.mod`; the lead confirms them once (`thread` op `checks`).
- Runs: after each agent turn that changed files, in the background at the lowest priority;
  on the base once per base commit, in 1 base worktree per repo.
- Scanners (no setup): gitleaks on the lines the branch adds; osv-scanner when a lockfile changes
  (only vulnerabilities the base lacks count). Missing tool: the check shows `–`.
- The ledger row: `tests ✓ 412 (+3) · lint ✓ · types – · secrets ✓ · deps –`. It goes to the
  reviewer, the ship gate and the PR body. A file with findings of a red check shows `✗n` in
  its head.
- An agent that reports review or done while a check is red, stale, still running or not
  confirmed, or while source files changed with 0 test change, gets `not verified: …` next to
  its status in the thread, and reads the same in its tool reply.
- Red checks go to the agents with their next message (their failures only, once per change).
- The reviewer (`ctrl+.` → `V`) gets the ledger: it judges what a linter cannot.

### Benchmarks

codehead measures the branch against its base and takes the verdict from the measurement.

- Benches: `.codehead/bench.toml` (git-tracked), confirmed once by the lead (`thread` op `bench`).
  codehead finds candidates: `cargo bench` / criterion, `go test -bench`, pytest-benchmark,
  vitest / tinybench `bench`, `hyperfine` and `oha` lines in the justfile / Makefile, k6 scripts.

  ```toml
  threshold = 3.0 # percent
  runs = 15       # per side
  bench_host = "" # "ssh:<host>": a quiet box (not wired yet: runs here, the ledger says so)

  [bench.parse_large]
  cmd = "target/release/app parse fixtures/big.json"
  build = "cargo build --release"
  paths = ["src/parser/**"] # due when a changed file matches
  metric = "time"           # time · memory · size
  ```

- Due: a changed file matches `paths`; the classifier marks a group perf-relevant (benches with
  0 `paths`); a sequence named `performance` (every bench); `B`; before ship. Automatic runs only once
  every agent of the thread is idle.
- How: 2 bench checkouts apart from the agents' worktrees (the base, the branch's snapshot), both
  built; hyperfine in rounds that swap the order, so drift hits both sides. 1 measurement per
  machine at a time, at the lowest priority, never while a compiler runs on the machine.
- Base cache: the base build is kept per base commit, bench and machine (CPU, kernel,
  governor): main moves → the base builds once, for every thread.
- Verdict: a regression only when the branch is slower by more than `threshold` % and outside
  both stddevs. The ledger: `bench ✓ parse_large −4.1 % ±0.8`; the PR body gets a table.
- A perf-relevant change with 0 bench that covers it: the lead proposes one to you first, then
  commits it as its own first commit (the stack's bottom layer), so it measures main too.
- Needs [hyperfine](https://github.com/sharkdp/hyperfine) (≥ 1.19 for `memory`); the install
  script installs it with `--with-extras`. Missing: the bench shows `–`.

### Ship gate

Push, PR, merge and ship ask first when anything is open: a red or stale check, unconfirmed
checks, a bench regression or a due bench with 0 result (it starts then), unread files, source
changed with 0 test change. `y` ships anyway; the override goes
into the ledger and the PR body (`Shipped with an override by owner: …`).

<figure class="shot">
<a href="/shots/docs-gate.webp"><img src="/shots/docs-gate.webp" width="1920" height="1080" loading="lazy" decoding="async" alt="The ship gate over the changes view: what is still open, and the question Ship anyway?"></a>
</figure>

## Staging and stashing lines

- `s` stages the selected lines (0 selection: the file or hunk under the cursor); `u` unstages a file or a hunk.
- `z` stashes the selected lines out of the worktree. The agent that wrote them names the
  entry; `↺` has the agent put them back at their place.
- `m` opens the commit message: `ctrl+g` drafts it from the staged diff.
- `ctrl+.` → uncommit in the panel uncommits unpushed commits: the files stay, the messages go
  back into the commit box.

## Undo a turn

`> undo` takes back what the agents' last turn changed, edit by edit. Lines you saved in the same
files meanwhile, or since, stay. Where your change sits on the agent's own lines, codehead leaves
the file as it is and names it. The same goes for a file a command wrote while you typed in the
code tab: it can be yours. The files as they were before the undo stay in
`refs/codehead/undo/<thread>`, and the agent learns of the change at its next turn.

## Ship

`ctrl+.` in the panel opens its actions right of it; under **ship**: only the steps valid now,
each with its state. Push, rebase on the
base, push and open the pull request, merge when the checks pass. A failed CI run sends its log
to the agents. The [merge view](/docs/dx/merge/) (`F4`) then shows the pull request: checks,
comments, labels, merge.

All keys of the changes view: [keys reference](/docs/reference/keys/#changes-view).

## Recipes

- [Get a second opinion before you merge](/docs/recipes/second-opinion/)
- [Prove a speedup with numbers](/docs/recipes/prove-a-speedup/)
- [Share sequences and checks with your team](/docs/recipes/share-with-team/)
