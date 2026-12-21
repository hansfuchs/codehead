---
title: Fix a bug with a test that proves it
description: A bug report in; a failing test, a fix and a green ledger row out.
---

> **Use when** you have a bug report, a stack trace or a failed run.

**You need:** 1 agent and a repository with a test command. 0 setup.

## Steps

1. Paste the report on the **new** tab (`F2`): what you did, what happened, what you expected.
2. End it with `#repro-fix`, or pick the sequence `bug fix` on the agent's card (`ctrl+.` → sequence).
3. Start with `ctrl+enter`. The agent writes a test that fails because of the bug, finds the root cause
   and fixes it there.
4. Wait for the ledger. codehead runs your tests itself and takes the result from their exit code.
5. Open the changes view (`F2`) and read the test first: does it describe your bug?

## The prompt

```text
The login form clears every field after a validation error.

Steps: open /login, enter a bad email, submit.
Expected: the fields keep their text.

#repro-fix
```

## Proof

- **The stream** shows the test fail before the fix and pass after it.
- **The ledger row** counts the new test: `(+1)`.

```text
 ▸ check ✗ login keeps its fields: 1 of 1 test failed
 ▸ change login_form.rs +4 −1
 ▸ check ✓ 412 tests passed

 tests ✓ 412 (+1) · lint ✓
```

A report of done with changed code and 0 changed tests shows `not verified` next to the agent's
status.

## Variations

- **A trace from an error tracker or CI**: paste it as it is. Long text becomes an attachment.
- **Not reproducible**: after 30 minutes the agent reports what it tried and the likeliest cause, as
  blocked. Answer with the missing detail.
- **Only the cause, 0 fix**: replace `#repro-fix` with "Find the root cause with file:line
  evidence. Change nothing."

## See also

[Sequences](/docs/dx/sequences/) · [The evidence ledger](/docs/dx/review/#the-evidence-ledger) ·
[Shortcuts](/docs/dx/shortcuts/)
