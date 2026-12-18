---
title: From Conductor
description: Your scripts and worktrees in codehead, and what has no equal here.
---

Your repository, its branches and `.worktreeinclude` come along. A `conductor.json` runs as it is;
scripts from Conductor's settings you copy once. Chats stay in Conductor. Both can stay installed.

## Not in codehead

- **No Mac app**: it runs in your terminal, on macOS and Linux.
- **No cloud workspaces**: agents run on your machine.
- **No Run button.** Agents start dev servers themselves, each on its own URL with
  [portless](/docs/concepts/threads/#worktrees).
- **No import of chats.** A new thread starts from the branch, not from the conversation.

## What maps to what

| Conductor | codehead |
| --- | --- |
| workspace | a [thread](/docs/concepts/threads/) with its own branch and worktree |
| setup script | `.codehead/setup`, else `scripts.setup` in `conductor.json` |
| archive script | `.codehead/teardown`, else `scripts.archive` in `conductor.json` |
| run script | no equal; `portless run <command>` in the chat |
| `.worktreeinclude` | the same file, 1 literal path per line: 0 patterns, see step 2 |
| `CONDUCTOR_PORT` to `+9` | the same 10 ports, also as `CODEHEAD_PORT` |
| diff view, comments | the [changes view](/docs/dx/review/) (`F3`) |
| checks of a pull request | the [merge view](/docs/dx/merge/) (`F4`); your local checks in the ledger |
| archive a workspace | `ctrl+.` → `a` on the thread's row |
| Linear, GitHub issues | [issue trackers](/docs/guides/issue-trackers/), with `>issue` |

## 1. Start in the same repository

Use the folder Conductor uses as the repository root, not a new clone. Your branches are there.

```sh
curl -fsSL https://codehead.sh/install | sh
cd ~/projects/my-app
codehead
```

## 2. Bring your scripts

**With a `conductor.json` in the repository**: nothing to do. The **branch** row shows `runs
conductor.json scripts.setup`.

**With scripts in Conductor's settings** (the current default) or in `.conductor/settings.toml`:
codehead reads neither. Copy the text of the setup script into `.codehead/setup` and the archive script
into `.codehead/teardown`, then commit both.

```sh
#!/bin/sh
# .codehead/setup
set -e
cp "$CONDUCTOR_ROOT_PATH/.env.local" .env.local
pnpm install --frozen-lockfile
```

Check 3 things:

- **The shell.** codehead runs the scripts with `sh`. Conductor uses `zsh` on a Mac: a script with `[[`
  or arrays needs a line like `zsh scripts/setup.zsh`.
- **The variables.** Set: `CONDUCTOR_ROOT_PATH`, `CONDUCTOR_WORKSPACE_PATH`,
  `CONDUCTOR_WORKSPACE_NAME`, `CONDUCTOR_PORT`. Not set: `CONDUCTOR_DEFAULT_BRANCH`,
  `CONDUCTOR_IS_LOCAL`.
- **`.worktreeinclude`.** codehead takes paths, not patterns. Write `.env.local` and `apps/web/.env`, not
  `.env*`. Without the file, codehead copies each ignored `.env*` file by itself.

## 3. Bring an open workspace

Start codehead inside the workspace's folder and pick **current branch** on the **branch** row. The
thread works there, uncommitted files included.

```sh
cd <the workspace's folder>
codehead
```

Or push the branch in Conductor and pick it on the **branch** row of a new thread, as a new worktree.

> Commit and push a workspace's branch before you archive it in Conductor. Archiving removes the
> folder, and a thread that works in it loses its files.

## 4. Run the first thread

Write a small task on the **new** tab, pick **+ new branch + worktree**, `ctrl+enter`. The setup script
shows as the 1st tool run in the chat. When it fails, its output is in that row and the agents get it
too.

## Your day, before and after

| | Conductor | codehead |
| --- | --- | --- |
| Start | new workspace, prompt | **new** tab, prompt, `ctrl+enter` |
| Switch | the sidebar | the threads sidebar (`alt+t`) |
| Run the app | the Run button | ask the agent; its URL shows on the top row |
| Review | the diff, file by file | the risky files first, `v` marks what you read |
| Ship | create the pull request | `ctrl+.` in the panel → **ship** |
| Clean up | archive the workspace | `ctrl+.` → `a`; `ctrl+.` → `u` brings branch and worktree back |

## New here

- **Your tests after each turn.** codehead runs them and keeps the
  [results per thread](/docs/dx/review/#the-evidence-ledger).
- **A sandbox.** Each agent runs in an [OS sandbox](/docs/concepts/agents/#sandbox), in every mode.
- **Agents on 1 thread together.** One writes, another on a different model reviews:
  [agents together](/docs/concepts/messaging/).

---

Checked against Conductor's public docs on 2026-12-17, not against the app. Wrong? Edit this page.
