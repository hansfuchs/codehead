---
title: Features by key
description: What the keys do, by area. A short tour; the key reference has every key.
---

<!-- DRAFT 2026-11-28: copy by an agent, the owner rewrites it before a deploy -->

Checked against the [key reference](/docs/reference/keys/) on 2026-11-28. `ctrl+.` opens the
actions of the thing in focus, each with its letter.

## Prompt

| Key | What it does |
| --- | --- |
| a path (`src/`, `~/x/`) | a dropdown of that folder's entries; names with spaces get quoted |
| `@` | agents to add to the thread |
| `>` | commands: `>sub <task>` starts a sub-thread, `> flow` picks a flow, `> undo` puts the files back as before the agents' last turn |
| `#` | your [shortcuts](/docs/concepts/shortcuts/): saved prompt text |
| `!` | shell mode: `enter` runs the command, the thread shows its output |
| `ctrl+v` | paste a clipboard image |
| `ctrl+p` | the menu, from every field: threads, quick commands, merge, search |
| `ctrl+enter` | send |

## Stream

| Key | What it does |
| --- | --- |
| `esc` | back to live, else interrupt the running turns |
| `1`-`9`, `space` | answer an agent's question or permission request |
| `ctrl+.` → `o` / `t` / `c` | open or close all tool runs, all thoughts, the tokens box |
| `ctrl+f` | search the chat: messages, notes, shell, tool calls |
| `ctrl+n` | notifications: questions, blocked agents, failed checks, usage limits |
| `F1`-`F4` | chat, changes, merge, files view |

## Changes view

| Key | What it does |
| --- | --- |
| `v` | mark a hunk or a file read; it folds |
| `c` | comment on the selected lines |
| `ctrl+enter` | send the open comments to the lead agent |
| `ctrl+.` → `V` | the reviewer reads the diff; findings show under their line |
| `B` | run the benchmarks base vs branch now |
| `s`, `a` / `u` | stage the selected lines; stage or unstage a file or hunk |
| `z` | stash the selected lines out of the worktree |
| `m`, then `ctrl+g` | the commit message, drafted from the staged diff |
| `e` | open the line in your IDE |
| `ctrl+.` → **ship** | push, rebase, open the pull request, merge |

## Environment

- A worktree per thread, on request: gitignored `.env*` files copied, your setup script run
  (`.codehead/setup`, `.agents/setup`, `conductor.json`). See [threads](/docs/concepts/threads/).
- A detached host per thread: close the terminal, the agents finish their turn.
- `codehead ctl <thread> '<json>'` scripts a thread. Records are plain JSON
  ([files](/docs/reference/files/)).
