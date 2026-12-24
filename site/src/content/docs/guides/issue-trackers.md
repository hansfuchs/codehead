---
title: Issue trackers
description: GitHub Issues, GitLab issues, Linear. An issue becomes a thread; the tracker hears back.
---

An issue becomes a task: its text, comments and images go into the prompt, the tracker's branch
name becomes the thread's branch. When the thread opens a PR or the PR merges, codehead moves the
issue. 0 webhooks: codehead polls when you open the picker or the thread.

## Set up

**settings → trackers** edits the repo of the task screen: kind, status back, the state names,
the Linear API key (masked, into the keychain). It writes 1 file per repo,
`.codehead/tracker.toml` (commit it, the team shares it):

```toml
[tracker]
kind = "linear"        # github | gitlab | linear
team = "ENG"           # linear: the team key (empty: the issues assigned to you)
status = true          # status back: start, PR, merge move the issue (default: on)

[tracker.states]       # linear: workflow state names; github / gitlab: labels
started = "In Progress"
review = "In Review"
done = "Done"
```

| Tracker | Needs |
| --- | --- |
| GitHub Issues | `gh`, logged in (`gh auth login`) |
| GitLab issues | `glab`, logged in (`glab auth login`) |
| Linear | a personal API key: `$LINEAR_API_KEY`, or `codehead linear-key` (reads it from stdin into the keychain) |

Images in private issues download with the same login: `gh`'s token, `glab`'s token or
`$GITLAB_TOKEN` (GitLab 17.4+), the Linear key. A token goes only to its tracker's own host.

Without `[tracker.states]`: Linear uses its default workflow names; GitHub and GitLab set 0 labels
(start assigns you, done closes the issue).

## Issue → thread

On the task screen, the **issue** row sits below the repo row. `enter` on it, or
`>issue` in the prompt, opens the picker: the open issues, `●` marks an issue that already has a
thread. Type to filter.

- an issue with a thread: `enter` opens that thread (1 issue, 1 thread chain)
- another issue: `enter` fills the title, the prompt (text, comments, image files) and the branch
- GitHub: the thread's branch shows under the issue's **Development** links. When GitHub refuses
  the link (base commit not pushed, branch name taken), the chat and the notifications show a
  `tracker` error; the thread goes on, the PR's `Closes #12` still links it
- `backspace` on the issue row drops the pick

A handoff keeps the issue: it attaches to the thread chain, not to 1 thread.

## Status back

| Thread | Tracker |
| --- | --- |
| starts | started (`In Progress`) |
| a PR opens on its branch | review (`In Review`), the PR linked |
| the PR merges | done |

The task text asks the agent to add `Closes #12` / `Fixes ENG-12` to the PR description. Turn it
all off with `status = false`.

## New comments

When a thread opens, codehead reads its issue's comments. New ones show as 1 muted row in the
chat. `ctrl+.` in the prompt opens the menu: **send the new comments to the lead**, or
**dismiss the new comments**. codehead never sends them on its own.

## Recipes

- [Take an issue to a merged pull request](/docs/recipes/issue-to-merge/)
