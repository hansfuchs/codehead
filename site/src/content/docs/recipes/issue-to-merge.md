---
title: Take an issue to a merged pull request
description: Pick an issue, let an agent work on it, ship it. The tracker follows along.
---

> **Use when** the work is already written down in GitHub Issues, GitLab or Linear.

**You need:** 1 agent, the tracker set up once ([issue trackers](/docs/guides/issue-trackers/#set-up)),
and `gh` logged in for the pull request.

## Steps

1. On the **new** tab, type `>issue` and pick one. The title, the prompt and the branch fill in, with the
   issue's comments and images.
2. Add 1 line of scope at the end of the prompt. Pick **+ new branch + worktree** on the **branch**
   row, then `ctrl+enter`. The issue moves to *In Progress*.
3. Read the diff in the changes view (`F2`) while the agent works. codehead runs your checks after each
   turn that changed files.
4. `←` to the panel, `ctrl+.` → **ship** → push and open the pull request. The issue moves to
   *In Review*.
5. In the merge view (`F4`), answer the reviews and watch the checks. Then `enter` twice on
   **merge**. The issue moves to *Done*.

## The prompt

The issue is the prompt. The line you add keeps the change small:

```text
Scope: only the CSV export. The PDF export has its own issue.
```

## Proof

- **The pull request** holds the ledger row and `Closes #12` (Linear: `Fixes ENG-12`).
- **The tracker** shows the 3 moves: started, in review, done.
- **The issue** links the pull request.

Without `[tracker.states]` in `.codehead/tracker.toml`, GitHub and GitLab set 0 labels: the start
assigns the issue to you and the merge closes it.

## Variations

- **3 issues at once**: start 3 threads, each in its own worktree. They never write to the same files.
- **The issue changed**: new comments show as a row in the chat. `ctrl+.` in the prompt sends them to the
  lead.
- **A bug report**: pick the sequence `bug fix` on the agent's card, see
  [fix a bug](/docs/recipes/fix-a-bug/).

## See also

[Issue trackers](/docs/guides/issue-trackers/) · [Merge](/docs/dx/merge/) ·
[Worktrees](/docs/concepts/threads/#worktrees)
