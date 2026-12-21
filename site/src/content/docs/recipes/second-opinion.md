---
title: Get a second opinion before you merge
description: Another model reviews the diff, the lead fixes what it finds, you read what is left.
---

> **Use when** a change touches logic you would not merge on 1 model's word. Cost: about 1 extra
> agent turn per round.

**You need:** 2 [agents](/docs/concepts/agents/) on different harnesses or models, for example EVA on
`claude/opus` and HAL on `codex`.

## Steps

1. Let the lead finish its change. Its ledger row is green or names what is red.
2. Send `#review` (below). The lead calls in an agent whose harness or model differs from its own.
3. Open the changes view (`F2`). The reviewer writes 1 comment per finding, with a severity, on its
   line.
4. Watch the rounds in the chat: the lead fixes a finding or answers why not, then asks for the
   next round. It stops at 0 findings of medium or higher, or after 3 rounds.
5. Read the files yourself, `v` on each. Write your own comment with `c`.

## The prompt

```text
#review
Look hard at the retry limits and at what happens when the queue is empty.
```

The 2nd line is yours: name the part you worry about.

## Proof

- **The comments**: in the panel of the changes view, each one is resolved with a note, or still
  open and named in the lead's report.
- **The ledger row** is green after the last fix, not before it.
- **The summary row** reads `5/5 reviewed`: you saw every file.

```text
 EVA done · 4 findings: 3 fixed, 1 answered
 tests ✓ 412 (+3) · lint ✓ · types ✓ · secrets ✓
```

## Variations

- **Every time**: pick the sequence `thorough` on the agent's card. It also has the plan challenged before
  any code.
- **1 read-only pass, 0 rounds**: `ctrl+.` → `V` in the changes view. A side job reviews the uncommitted
  diff and puts its findings under the lines.
- **Out of the thread's history**: `>sub #review` runs it in a sub-thread; only the result comes back.

## See also

[Shortcuts](/docs/dx/shortcuts/) · [Review and checks](/docs/dx/review/) ·
[Agents together](/docs/concepts/messaging/) · [Sequences](/docs/dx/sequences/)
