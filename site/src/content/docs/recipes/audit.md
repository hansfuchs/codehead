---
title: Audit a repo you inherited
description: A ranked list of what is wrong, then the fixes as draft threads.
---

> **Use when** you take over code you did not write, or before you build on it. Cost: 1 long turn;
> a big repository takes several.

**You need:** 1 agent on a strong model. 0 setup.

## Steps

1. Start `codehead` in the repository and open the **new** tab (`F2`).
2. Pick the sequence `audit` on the agent's card (`ctrl+.` → sequence). It changes 0 code.
3. Write what matters to you in the prompt, then `ctrl+enter`.
4. Read the report: what the repository does, then findings to fix now, soon, or when there is
   time. Each one has a concrete case that goes wrong.
5. Answer with the numbers you want fixed. Ask for 1 draft thread per finding, and start them from the
   **new** tab.

## The prompt

```text
Audit this repo. We expect 200 users at the same time and store payments.
Go deep in src/billing and in the job queue.
```

After the report:

```text
Write 1 draft thread each for 2, 3 and 5. Put the failing case into the task.
```

## Proof

- **The changes view** (`F2`) shows 0 files.
- **Each finding** names an input and the wrong result. Try 1 yourself before you trust the list.
- **The last line**, `Not checked:`, names what the agent did not read.

```text
 Must fix    1. A refund runs twice when the job restarts
 Should fix  2. 0 test for the currency rounding
 Verdict: fix 1 before the next release.
 Not checked: src/legacy/, the mobile client.
```

## Variations

- **Only security**: send `#security` in a thread that works on the code. It also fixes what it finds.
- **1 folder**: name it in the prompt. The report gets deeper.
- **A 2nd reader**: `@HAL` on the same thread: "Check findings 1 to 5. Which are wrong?"

## See also

[Sequences](/docs/dx/sequences/) · [Drafts](/docs/concepts/tasks/#drafts) ·
[Fix a bug with a test](/docs/recipes/fix-a-bug/)
