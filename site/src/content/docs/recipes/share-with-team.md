---
title: Share sequences and checks with your team
description: Put the way you work into the repository, so every thread starts with it.
---

> **Use when** more than 1 person runs agents on the same repository.

**You need:** a sequence you like and a repository your team pulls from.

## Steps

1. Settings (`F4`) → **sequences**: `D` on `default` makes a copy. `enter` opens its steps, `a` adds one,
   for example `peer-review`; `g` makes a step wait for your approval.
2. `m` moves the sequence from your user folder into the repository: `.codehead/sequences/`.
3. Let the lead confirm the checks (the prompt below). They go into `.codehead/checks.toml`.
4. Add what a new worktree needs: a `.codehead/setup` script (runs with `sh`), and `.worktreeinclude` with the
   ignored files to copy.
5. Commit the files.

   ```sh
   git add .codehead .worktreeinclude
   git commit -m "codehead: shared sequence, checks, setup"
   ```

## The prompt

```text
Find the test, lint, type and format commands of this repo.
Run each one once, then confirm them for codehead. Leave out a command that needs a secret.
```

## Proof

Ask a teammate to pull and start a thread:

- **The agent's card** lists your sequence.
- **The setup** shows as a tool run before the 1st turn.
- **The ledger row** has the same checks as yours.

```text
.codehead/
  checks.toml
  sequences/careful.toml
  setup
.worktreeinclude
```

## Variations

- **1 step for all sequences**: a shared step lives in `.codehead/steps/`. Edit it once, every sequence that uses
  it changes.
- **Only 1 gate more**: a sequence with `extends = "default"` holds just the added step.
- **Shared issue states**: commit `.codehead/tracker.toml` too, see
  [issue trackers](/docs/guides/issue-trackers/).

> Commit 0 secrets: `.worktreeinclude` holds paths, never values. The `.env` files it copies stay
> ignored by git.

## See also

[Sequences](/docs/dx/sequences/) · [The evidence ledger](/docs/dx/review/#the-evidence-ledger) ·
[Worktrees](/docs/concepts/threads/#worktrees)
