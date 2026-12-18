---
title: Merge
description: The pull request list and the merge view. Checks, comments, labels and the merge, from the terminal.
---

The merge view shows a pull request: its state, checks, comments, description and diff. You
answer reviews, set labels and merge there.

<figure class="shot">
<a href="/shots/docs-merge.webp"><img src="/shots/docs-merge.webp" width="1920" height="1080" loading="lazy" decoding="async" alt="A pull request on the merge tab: ready to merge, its checks and its comments, the list of pull requests on the left"></a>
</figure>

codehead has 2 places for it:

| Where | Key | What it shows |
| --- | --- | --- |
| a thread | `F4`, `alt+4` | the pull requests of the thread, next to the chat |
| the start screen | `F3`, `alt+3` | all pull requests of your account, 1 of them open |

## What it needs

- [`gh`](https://cli.github.com), logged in (`gh auth login`). codehead has no token of its own:
  each read and each action is a `gh` call with your login.
- An org with SAML SSO needs its own grant for `gh`: `gh auth refresh`. The head of the list
  names such orgs.
- GitLab: with `glab` logged in, merge requests show in the list. `enter` opens them in the
  browser; the merge view itself is for GitHub.

## The pull request list

1 flat list, the latest activity first: your own pull requests, those that involve you, and
those of the repos of your account and orgs. A repo with 0 pull requests never shows.

Filter lines over the list, each with 1 pick:

| Line | Choices |
| --- | --- |
| provider | all, GitHub, GitLab (only with both CLIs logged in) |
| owner | personal, each org with pull requests, other (repos of others), all |
| scope | mine, assigned to me, review requested, involves me, all |
| state | open (drafts too), merged, closed, all |
| repo | all, the repos of the picked owner, each with its count |
| author | all, the authors of the pull requests the lines above keep |
| updated | `from` and `to`: the days of the last activity; `any`: 0 limit on that side |

With codehead [spaces](/docs/concepts/spaces/), a row `space` stands above these lines: a pull
request belongs to the space that lists its GitHub owner (`←` `→` pick, 1 pick for every tab).

The picks stay for the next start. A row shows the state, repo, number, title, author, the
review (`✓` approved, `±` changes requested, `◷` a review waits), the time since the last
activity and the pull request's thread.

From 130 columns the list is a sidebar of 60 columns, left of the open pull request. `tab` (or
`enter` on a row) gives the keys to the pull request, `shift+tab` or `esc` gives them back to
the list. In a narrower terminal you see the list or the pull request.

The prompt under the pull request writes a new thread's task: `ctrl+enter` opens the new tab with
your text, the URL, the state, the failed checks with their links and the open review threads.
Pick the branch and the agents there, then send.

## The pull requests of a thread

A thread shows the pull request of its branch (a GitHub remote), and each pull request whose
link an agent or a tool wrote into the thread. Links to pull requests that GitHub does not know
never show.

The same list as on the start screen stands left of the pull request (from 130 columns of the
pane), with the pull requests of the thread only. `[` and `]` open the previous / next one. In a
narrower pane you see the pull request; `esc` shows the list.

The filter lines start on the thread: every owner, every state, and you as the author. A line
shows only when the thread gives it 2 choices: the line `author` shows when the thread has pull
requests of others. A thread with 0 pull requests of your own shows every author.

## The merge view

The view is a column of stops. `↑` `↓` move between them, `enter` acts on the stop in focus.

| Stop | `enter` |
| --- | --- |
| title | edit it |
| labels | add a label; `d d` on a label removes it |
| state | the menu: convert to draft, ready for review, close, reopen. A pull request of another author: approve, request changes with a text |
| update | the agents update the branch: a merge of the base, conflicts resolved, 0 rebase, 0 force push (`enter` twice) |
| merge | `enter` twice: merge with the method of the repo. Not ready yet: auto-merge. A repo with a merge queue: into the queue |
| checks | `→` shows each run with its result and time; `ctrl+enter` opens a run on GitHub |
| views | `<` `>`: comments, description, changes |

The merge box holds the state, update and merge. It names what blocks the merge: a draft,
conflicts, failed checks, a requested change, a rule of the base branch.

The title, the branches, the labels, the merge box and the comments share 1 width: 84 columns
at most. Long titles, branch names and label rows wrap. The additions, deletions, files and
commits have their own row under the branches.

The 3 views:

- **comments** (the default): reviews and line threads, the latest first, with absolute dates
  (`2026-11-29 14:05`). `enter` on a thread replies; your own comments: edit, delete.
- **description**: the text of the pull request, `enter` edits it.
- **changes**: the diff of the pull request in the [changes view](/docs/dx/review/), read
  only.

`o` opens the stop in focus on GitHub. `ctrl+.` lists the actions of the stop.

## How often it reads

| What | Every |
| --- | --- |
| the open pull request | 30 s |
| while checks run | 20 s |
| for 2 min after an edit | 12 s |
| a merged or closed pull request | 6 times slower |
| the list | when it is older than 2 min |

The reads stop when the view is hidden, and after 5 min without a key. `r` reads now.

All keys: [the pull request list](/docs/reference/keys/#pull-request-list),
[the merge view](/docs/reference/keys/#merge-view).

## Recipes

- [Clear PR feedback from the terminal](/docs/recipes/pr-feedback/)
- [Fan out a refactor into small pull requests](/docs/recipes/fan-out/)
