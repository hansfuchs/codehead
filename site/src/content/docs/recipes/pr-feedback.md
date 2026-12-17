---
title: Clear PR feedback from the terminal
description: Open review comments and red checks, worked off by an agent, merged by you.
---

> **Use when** your pull request has review comments or a failed check.

**You need:** 1 agent and [`gh`](https://cli.github.com), logged in (`gh auth login`).

## Steps

1. On the start screen, open the merge tab (`F3`). Set the line `scope` to **mine** and open the pull
   request with `enter`.
2. `tab` moves to the prompt under it. Write the task, then `ctrl+enter`: the new tab opens with your
   text, the URL, the state, the failed checks with their links and the open review threads.
3. On the **branch** row, pick the pull request's branch. Pick an agent, then `ctrl+enter` starts the
   thread.
4. Let it work. It fixes a comment or answers it, commits, pushes and waits for the new checks.
5. Back in the merge view, read its answers and reply yourself where a decision is yours.
6. `enter` twice on **merge** once the box says *ready to merge*.

## The prompt

```text
#address-pr-review
1 commit per comment. 0 force push.
A comment that needs a decision from me: list it, change 0 code for it.
```

## Proof

- **The merge box** says *ready to merge* and names the reviewers with `✓`.
- **The checks row** has 0 failed on the last commit.
- **The comments** view shows each thread with an answer or as resolved.

```text
 ✓ ready to merge
   all requirements are met · reviews: mira ✓
 ▸ checks  4 passed
```

## Variations

- **Only CI is red**: send `#green-ci`. It fixes the cause, never skips a test, and stops after 3 rounds.
- **Conflicts with the base**: the **update** stop has the agents merge the base and resolve them, with
  0 rebase and 0 force push.
- **A teammate's pull request**: set `scope` to **review requested**, open it and ask: "Review this
  diff. Report the findings to me. Post 0 comments."

## See also

[Merge](/docs/dx/merge/) · [Shortcuts](/docs/dx/shortcuts/) ·
[Get a second opinion](/docs/recipes/second-opinion/)
