---
title: Tasks
description: The new tab, where a thread starts.
---

A task is what you write on the **new** tab before a thread starts: a prompt, a title, notes,
agents and a place to work. Starting it makes a thread and sends the task to every picked
agent as its first message. The prompt comes first; the title is optional: 0 title, the
prompt's 1st line names the thread (and its branch). Type, then `ctrl+enter`. `↑` `↓`
move between the fields; `F1`-`F4` (`alt+1`-`alt+4`) switch tabs.

## Prompt

- `@` lists agent names. `>` lists commands: files, notes, threads, artifacts and skills.
- A path (`src/`, `./a/b`, `~/x/`) lists that directory as you type (relative: from the picked repo). `tab` inserts the row.
- `ctrl+v` pastes a clipboard image as `[Image #n]`. Text over 1024 characters becomes
  `[Pasted text #n +L lines]`. Both go into the message as attachments.
- Pasted code (any length) goes in as a fenced code block, tagged with its language
  (`rs`, `py`, ...; 0 match: no tag). Edit the tag after the backticks. Inside a code block, a
  paste stays as is. Code blocks show syntax colors as you type.
- Markdown lists continue on `enter`. `-` / `*` / `+` items show as `•`.

## Context

The threads sidebar (`alt+t` on the start screen) has a **claude** view: your recent Claude Code
sessions. `enter` on one opens the new tab in its directory, with its last response as context;
`c` adds only the context. On a thread's row, `c` adds that thread's last response. To name a
thread in the prompt: `>mention` → **threads**. The agents read it by its id.

## Where the work runs

The **branch** row picks the place: `enter` lists them.

- the current branch (default): the thread works in place,
- `main` or another branch (newest commit first),
- a new branch in the main checkout,
- a new branch with its own worktree (`-b` sets this). codehead makes the worktree under
  `~/.local/share/codehead/worktrees/<repo>/<branch>`.

Outside a git repository, the thread works in the current directory.

0 title: the agents name the thread (and its branch) after its work.

## Drafts

An unsent task is saved after every key to `~/.cache/codehead/drafts`. The new tab shows
**view drafts (n)** on top. A started thread drops its draft; drafts older than 30 days go.
`n` in the menu always opens an empty form: the task on screen stays in the drafts list.

An idea for later (a usage limit hit, a thread you do not want yet): **save as draft** (right of
**view drafts**) or `ctrl+s` saves the task as a kept draft and empties the form. Kept drafts show
**★ saved** in the list and never expire.

## Recipes

- [Take an issue to a merged pull request](/docs/recipes/issue-to-merge/)
- [Fan out a refactor into small pull requests](/docs/recipes/fan-out/)
