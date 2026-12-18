---
title: From a worktree desktop app
description: "Paradev, Orca and others: move the setup scripts, keep the worktrees."
---

Apps like Paradev (before: Superset) and Orca give each task a git worktree and run your coding CLI
in it. codehead does the same in a terminal. Your branches, the CLIs and their logins come along. 1
config file you convert by hand. Both can stay installed.

## Not in codehead

- **No phone app and no cloud machines.**
- **No terminal per workspace**, so a CLI codehead does not know has no place. It runs
  [19 harnesses](/docs/requirements/#a-harness).
- **No Run button** for a dev server: the agents start it, with its own URL per worktree.
- **No import of chats.**

## What maps to what

| | Paradev | Orca | codehead |
| --- | --- | --- | --- |
| Config | `.paradev/config.json` (or `.superset/`) | `orca.yaml` | files in `.codehead/` |
| Setup | `setup`, a list of commands | `scripts.setup` | `.codehead/setup` |
| Teardown | `teardown`, a list | `scripts.archive` | `.codehead/teardown` |
| Ignored files | copied in the setup | `.worktreeinclude` | `.worktreeinclude`, else each ignored `.env*` |
| Main checkout | `SUPERSET_ROOT_PATH` | `ORCA_ROOT_PATH` | `CODEHEAD_ROOT` |
| Worktree | `SUPERSET_WORKSPACE_PATH` | `ORCA_WORKTREE_PATH` | `CODEHEAD_WORKTREE` |
| Name | `SUPERSET_WORKSPACE_NAME` | `ORCA_WORKSPACE_NAME` | `CODEHEAD_BRANCH` |
| Ports | none | none | `CODEHEAD_PORT` to `+9` |

Paradev sets each variable a 2nd time with `PARADEV_` in front.

## 1. Install it next to the app

```sh
curl -fsSL https://codehead.sh/install | sh
cd ~/projects/my-app
codehead
```

Use the repository folder the app uses, not a new clone.

## 2. Convert the setup

Put the commands into `.codehead/setup`, 1 per line. The exports on top keep your old lines working, so
the script needs no other edit:

```sh
#!/bin/sh
# .codehead/setup
set -e
export SUPERSET_ROOT_PATH="$CODEHEAD_ROOT" SUPERSET_WORKSPACE_PATH="$CODEHEAD_WORKTREE"
export ORCA_ROOT_PATH="$CODEHEAD_ROOT" ORCA_WORKTREE_PATH="$CODEHEAD_WORKTREE"

bun install
cp "$SUPERSET_ROOT_PATH/.env" .env
```

Do the same for the teardown. codehead runs both with `sh`, not with `bash` or `zsh`.

Or let an agent do it:

```text
Convert the setup and teardown of .paradev/config.json or orca.yaml into .codehead/setup and
.codehead/teardown (POSIX sh). Use CODEHEAD_ROOT and CODEHEAD_WORKTREE. Leave the old file as it is.
```

Commit `.codehead/`: the next new worktree runs it.

## 3. Bring open work

Start codehead inside the app's worktree and pick **current branch** on the **branch** row. `git worktree
list` prints the folders.

```sh
git worktree list
cd <the worktree's folder>
codehead
```

> Do not delete a workspace in the old app while a thread works in its folder. The app removes the
> folder; Orca also removes the branch when it is merged. Commit and push first.

## 4. Run the first thread

Write a small task on the **new** tab, pick **+ new branch + worktree**, `ctrl+enter`. The row names what
the worktree gets, and the setup shows as the 1st tool run.

## Your day, before and after

| | Desktop app | codehead |
| --- | --- | --- |
| Start | new workspace, pick the CLI, prompt | **new** tab, prompt, `ctrl+enter` |
| Switch | a click in the sidebar | the threads sidebar (`alt+t`), or a click |
| Answer an agent | in its terminal | below the chat |
| Review | the diff | the risky files first, `v` marks what you read |
| Ship | the pull request dialog | `ctrl+.` in the panel → **ship** |
| Clean up | delete the workspace | `ctrl+.` → `a` archives; `ctrl+.` → `u` brings it back |

## New here

- **Your tests after each turn**, with the [results per thread](/docs/dx/review/#the-evidence-ledger).
- **A sandbox** around every agent, see [agents](/docs/concepts/agents/#sandbox).
- **2 models on 1 task**: see [get a second opinion](/docs/recipes/second-opinion/).

---

Checked against the public docs of Paradev (2.0.19) and Orca (1.4.312) on 2026-12-17, not against the
apps. Wrong? Edit this page.
