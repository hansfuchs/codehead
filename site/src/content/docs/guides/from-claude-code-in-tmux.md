---
title: From Claude Code in tmux
description: What your panes become, and what you keep using as it is.
---

You keep Claude Code, its login, `CLAUDE.md`, skills, hooks and MCP servers: codehead runs the same
`claude` on your machine. What you set up by hand: an agent, and the command that runs your tests.
tmux can stay: codehead runs in a pane too.

## Not in codehead

- **Any program in a pane.** codehead shows agents, diffs, pull requests and files. A log, a shell
  or a database client stays in tmux.
- **Your own layouts.** The views have fixed places.
- **Claude Code's own screen.** codehead runs `claude -p` and draws the chat itself, so slash
  commands that only open a Claude Code dialog have no place.
- **Image previews inside tmux.** The files view shows them only in a terminal of its own.

## What maps to what

| In tmux | In codehead |
| --- | --- |
| a window per task | a [thread](/docs/concepts/threads/): the task, its agents, every message |
| `claude` in a pane | an [agent](/docs/concepts/agents/) with a name, a model and a mode |
| detach, attach | close codehead: the agents go on. `codehead` or `codehead --view <thread>` comes back |
| `--dangerously-skip-permissions` | mode `autopilot`, inside an [OS sandbox](/docs/concepts/agents/#sandbox) |
| permission prompts | mode `supervised`: asked in the thread view |
| `git worktree add` | the **branch** row on the **new** tab: **+ new branch + worktree** |
| a pane with the tests | `.codehead/checks.toml`: runs after each turn that changed files |
| `git diff`, then remarks in the prompt | the changes view (`F3`): comments on lines, sent at once |
| a pane with your editor | the [code tab](/docs/dx/code-tab/) (`F1`): Helix or Neovim on the thread's worktree |
| `gh pr create`, `gh pr checks` | the ship menu and the merge view (`F4`) |
| a text you paste often | a [shortcut](/docs/dx/shortcuts/): `#review` |
| switching windows | the threads popup (`alt+t`), a notification when an agent needs you |

## 1. Install it next to tmux

```sh
curl -fsSL https://codehead.sh/install | sh
cd ~/projects/my-app
codehead
```

It changes 0 of your tmux or Claude Code config.

## 2. Make 1 agent

Settings (`F4`) → **agents** → a name, harness `claude`, mode `autopilot` or `supervised`. Leave the
model empty to use Claude Code's default.

## 3. Bring your open work

- **A pane that is almost done**: let it finish there. Commit, then start the next task in codehead.
- **A worktree with work in it**: start codehead inside it and pick **current branch** on the
  **branch** row. The thread works in that worktree, uncommitted files included.

  ```sh
  cd ../my-app-fix-login
  codehead
  ```

- **A recent Claude Code session**: the view `claude` of the start screen's threads popup (`alt+t`) lists them. It gives its
  last response to a new thread as context.

> Do not let a pane and a thread work in the same folder at the same time. 2 agents then write to the
> same files.

## 4. Give it your test command

Start a thread with this, once per repository:

```text
Find the test, lint, type and format commands of this repo.
Run each one once, then confirm them for codehead.
```

The answer goes into `.codehead/checks.toml`. Commit it.

## Your day, before and after

| | tmux | codehead |
| --- | --- | --- |
| Start | new window, worktree, `claude`, paste | **new** tab, task, `ctrl+enter` |
| While it works | look into each pane | `●` in the threads (`alt+t`) marks what is new |
| Agent has a question | you find it when you look | a notification, the question below the chat |
| Review | `git diff` from top to bottom | the risky files first, `v` marks what you read |
| Fix something | describe the place in words | `c` on the line |
| Ship | commit, push, `gh pr create` | `ctrl+.` in the panel → **ship** |

## New here

- **Checks you did not start.** The [evidence ledger](/docs/dx/review/#the-evidence-ledger) holds exit
  codes, not an agent's word.
- **A question before a push.** The [ship gate](/docs/dx/review/#ship-gate) names a red check or an
  unread file.
- **Other models on the same task.** Codex can review what Claude Code wrote:
  [get a second opinion](/docs/recipes/second-opinion/).
