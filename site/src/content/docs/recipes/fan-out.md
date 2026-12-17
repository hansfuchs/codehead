---
title: Fan out a refactor into small pull requests
description: 1 thread plans the slices, 1 thread per slice does the work, you merge them in order.
---

> **Use when** a change is too big to review in 1 pull request. Cost: 1 thread per slice.

**You need:** 1 agent or more, `gh` logged in, and a test suite you trust.

## Steps

1. Start a planning thread with the prompt below. It changes 0 files.
2. Read the slices. Send it back when 2 slices name the same file.
3. The agent writes 1 draft thread per slice. They wait on the **new** tab under **view drafts**.
4. Start the prep slice (the shared helpers) first. Ship and merge it.
5. Start the other slices, 2 or 3 at a time, each on a new branch with its own worktree.
6. Ship each slice as its own pull request and merge them in order.

## The prompt

```text
Migrate moment to date-fns. Find every use.
Propose 3 to 6 slices that touch 0 shared files, plus 1 prep slice for the shared helpers.
List the files of each slice. Change nothing.
```

After you agree with the slices:

```text
Write 1 draft thread per slice: the goal, its files, the files it must not touch, how to test it.
```

## Why slices must not overlap

2 threads that edit the same file both pass their own checks and conflict at the merge. The 2nd one
then has to redo part of its work. Files that every slice needs go into the prep slice, which merges
before the others start.

## Proof

- **Each pull request** has its own green ledger row.
- **The merge box** of each slice names 0 conflicts with the base.
- **The last slice** removes the old dependency, and the tests still pass.

## Variations

- **A slice grew**: ask its agent for 1 more draft thread for the rest.
- **1 slice needs another**: start it from that slice's branch on the **branch** row.
- **A small refactor**: 1 thread, 1 commit per slice.

## See also

[Drafts](/docs/concepts/tasks/#drafts) · [Worktrees](/docs/concepts/threads/#worktrees) ·
[Merge](/docs/dx/merge/)
