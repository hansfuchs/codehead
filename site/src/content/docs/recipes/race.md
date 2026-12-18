---
title: Race 2 agents on 1 task
description: The same task in 2 worktrees. You keep the better result.
---

> **Use when** you do not know which approach or which model fits. Cost: 2 times the tokens of 1
> thread.

**You need:** 2 agents, for example EVA and HAL, and a repository with checks.

## Steps

1. Open the form for the 1st agent, paste the task and start it with `ctrl+enter`:

   ```sh
   codehead -a EVA -b race/eva "rate limit the public API"
   ```

2. Do the same for the 2nd one, with the same task text:

   ```sh
   codehead -a HAL -b race/hal "rate limit the public API"
   ```

3. Wait for both. `alt+t` shows the 2 threads side by side in the sidebar.
4. Compare in this order: the ledger rows, the size of the diff, then the code (`F3` in each).
5. Ship the winner.
6. Delete the other thread: `ctrl+.` → `d` on its row, then `enter`. Its worktree goes, uncommitted files go into a git
   stash, a branch with unpushed commits stays.

## The prompt

Both agents get the same text, with a result you can measure:

```text
Rate limit the public API: 100 requests per minute per key, 429 above it.
Add a test for the 101st request. Touch only src/api/.
```

## Proof

Compare what codehead measured. An agent's summary is not a result.

```text
 race/eva   tests ✓ 418 (+6) · lint ✓     4 files  +120 −8
 race/hal   tests ✓ 415 (+3) · lint ✗ 2   9 files  +340 −51
```

A green row with a small diff wins over a long summary.

## Variations

- **1 agent, 2 approaches**: the same agent in both threads, 1 line of difference in the prompt ("use
  a token bucket" / "use a sliding window").
- **A race for speed**: let a benchmark decide, see
  [prove a speedup](/docs/recipes/prove-a-speedup/).
- **The loser had 1 good idea**: write it as a comment on the line in the winner's diff.

## See also

[Worktrees](/docs/concepts/threads/#worktrees) · [The CLI](/docs/reference/cli/) ·
[Review and checks](/docs/dx/review/)
