---
title: Cut the cost of a long thread
description: See where the tokens go, then continue with a short document in place of the history.
---

> **Use when** a phase of a long thread is done and the next one needs little of its history. Every
> model call sends the history again.

In the middle of a task, stay: the prompt cache makes a long history cheap, and `>compact` shortens
it.

**You need:** 1 running thread.

## Steps

1. Read where the tokens go. The thread's `>` command **tokens** posts the same report into the
   chat:

   ```sh
   codehead --tokens <thread>
   ```

2. Finish the current step, so the work has a clean point.
3. Type `>handoff`. A side model writes a document of 350 words at most: the goal, decisions with
   their reasons, failed approaches, open todos.
4. A new thread opens with the document in its prompt, on the same worktree and branch. Read it, add
   the next goal, send.
5. Keep side questions out of the new thread: ask them with `>sub`.

## The prompt

Add this below the handoff document:

```text
Next: the retry limit for uploads. Read only the files you need for it.
Ask the old thread's log when a decision is unclear.
```

A side question in its own sub-thread:

```text
>sub why does retry.rs cap at 30 min? 1 paragraph.
```

## Proof

Compare the 2 reports: the rows **tool output** and **model text** of the new thread start near 0.

```sh
codehead --tokens <old thread>
codehead --tokens <new thread>
```

## Variations

- **Wide reading**: ask the agent to use `workers`. They read on a cheap model and return quotes, so the
  files stay out of its context.
- **Side jobs on your own machine**: run the classifier, the reviewer and commit drafts on Ollama or
  LM Studio, see [models](/docs/concepts/models/#side-jobs).
- **A smaller agent for the rest**: pick another agent for the new thread. The document fits every
  harness.

## See also

[Handoff](/docs/concepts/threads/#handoff) · [Token report](/docs/concepts/threads/#token-report) ·
[Sub-threads](/docs/concepts/threads/#sub-threads)
