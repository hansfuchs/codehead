---
title: From herdr
description: A multiplexer shows your agents. What codehead adds, and what herdr keeps.
---

herdr shows many agents in real terminal panes. codehead runs agents for you and draws their
work: chat, diff, checks, pull request. Your CLIs, their logins and your worktrees come along. The 2
also work together: codehead runs in a herdr pane.

## Not in codehead

- **Real terminals.** An agent in codehead has no screen of its own, and other programs have no pane.
- **Agents on other machines.** herdr connects to machines over SSH. With codehead, use SSH yourself and
  run codehead there.
- **Every CLI.** codehead runs the [19 harnesses](/docs/requirements/#a-harness) it knows and commands
  that speak the Agent Client Protocol.
- **Windows.**

## What maps to what

| herdr | codehead |
| --- | --- |
| workspace | a repository; its threads sit together in the threads list |
| pane with an agent | a [thread](/docs/concepts/threads/) with 1 agent or more |
| state `blocked` | the agent waits on you: yellow, with a notification |
| state `done` | `●` unread on the thread's row |
| `ctrl+b q`, then `herdr` | `esc esc` and quit, then `codehead`: the agents go on |
| **New worktree** | the **branch** row: **+ new branch + worktree** |
| `~/.herdr/worktrees` | `~/.local/share/codehead/worktrees` |
| `herdr pane run`, `herdr agent wait` | `codehead ctl <thread> '<json>'`, see [scripting](/docs/concepts/threads/#scripting) |
| layouts | no equal: the views have fixed places |

## 1. Install it next to herdr

```sh
curl -fsSL https://codehead.sh/install | sh
cd ~/projects/my-app
codehead
```

It can run inside herdr. Image previews and some keys depend on what the outer terminal passes on, see
[troubleshooting](/docs/troubleshooting/#a-key-does-nothing).

## 2. Make an agent per CLI you use

Settings (`F4`) → **agents** → a name and the harness: `claude`, `codex`, `opencode`. It uses the login
the CLI already has.

## 3. Bring an open worktree

Let the agent in the pane finish, then start codehead in the same checkout and pick **current branch**
on the **branch** row:

```sh
cd ~/.herdr/worktrees/my-app/fix-login
codehead
```

Uncommitted files stay where they are, and the new thread sees them.

> **Delete worktree checkout** in herdr removes the folder. With modified files it asks a 2nd time,
> then forces it. Do not use it on a checkout a thread works in.

## 4. Keep what herdr does better

A dev server you want to watch, a log, a shell on another machine: leave them in herdr. Move the tasks
that end in a diff you have to read.

## Your day, before and after

| | herdr | codehead |
| --- | --- | --- |
| Start | a workspace, a pane, the CLI, the prompt | **new** tab, prompt, `ctrl+enter` |
| While it works | the state per pane | the state per agent, the chat, the checks |
| Answer | in the CLI's own screen | below the chat, the same way for each harness |
| Review | another tool | the changes view (`F3`), risky files first |
| Edit by hand | an editor in another pane | `e` on a line: the [code tab](/docs/dx/code-tab/) |
| Second agent | another pane; you carry the text over | `@HAL` on the same thread |
| Ship | another tool | `ctrl+.` in the panel → **ship** |

## New here

- **Tests and linters after each turn**, in the
  [evidence ledger](/docs/dx/review/#the-evidence-ledger).
- **Line comments** that go to the agents, see [review](/docs/dx/review/).
- **A sandbox** around every agent, see [agents](/docs/concepts/agents/#sandbox).

---

Checked against herdr's public docs (0.9.5) on 2026-12-17, not against the app. Wrong? Edit this page.
