---
title: Keep working when a plan limit hits
description: An agent with room left takes over in the same worktree.
---

> **Use when** your subscription runs into its 5-hour or weekly limit in the middle of a task.

**You need:** a 2nd agent with room left: on another harness, or on another account of the same one.

## Steps

1. Before the limit hits, add the 2nd login. An account of the same harness:

   ```sh
   codehead account add claude work
   ```

2. Make an agent on it: settings (`F4`) → **agents**, harness `claude@work`. Or an agent on another
   harness, for example `codex`.
3. Watch the tokens box in the thread view. It shows how much of each window is used.
4. At the limit, the thread offers an agent with room. `ctrl+.` → `r` lets it take over: it gets the
   old agent's last messages.
5. Send the next message as before.

With [spaces](/docs/concepts/spaces/), a subscription belongs to 1 space: add it under settings →
**spaces** with **+ Claude Code** or **+ Codex**.

## The prompt

The new agent knows the last messages, not the whole thread. Give it the state:

```text
You take over. Read the diff of this branch first, then go on with the last open step.
Tell me in 3 lines what is done and what is left before you change code.
```

## Proof

- **The stream** shows the old agent leave and the new one join.
- **The row under the prompt** names the same worktree and branch as before.
- **The ledger** runs again after the new agent's first change.

## Variations

- **0 other agent**: wait. codehead resumes the agent when the window resets, with codehead open or
  not.
- **Pick the replacement yourself**: `@`, `→` to **replace**, then the agent that leaves.
- **A long thread**: hand off first, so the new agent starts with a short document. See
  [cut the cost](/docs/recipes/cut-cost/).

## See also

[Plan limits](/docs/concepts/models/#plan-limits) ·
[Subscription accounts](/docs/concepts/agents/#subscription-accounts) ·
[Replacing an agent](/docs/concepts/messaging/#replacing-an-agent)
