---
title: Thread view
description: The agents, the stream, your prompt and the cost, in 1 terminal.
---

A thread opens on the **chat** tab, the keys in the prompt. `F1`-`F5` (`alt+1`-`alt+5`) pick a
view: code, changes, chat, merge, files. From 160 columns changes, merge and files have the chat and the prompt
on their right; narrower, the prompt below. The code tab is the editor alone. `tab` walks the regions (the view, the prompt).

<figure class="shot">
<a href="/shots/docs-ask.webp"><img src="/shots/docs-ask.webp" width="1920" height="1080" loading="lazy" decoding="async" alt="A thread where the agent DMON asks which partition key to use, with 4 options to pick from below the chat"></a>
</figure>

The thread view has these parts:

- **Threads** (`alt+t`): a popup over every tab, a card per thread: its title and age (`●` unread),
  its branch or folder, its state (a wave while agents work). The filters on top: repo (first this
  thread's), active / archived, space, status; `↑` from the 1st card goes to them, `←` `→` switch
  the repo. A typed filter searches every repo. `↑` `↓` move, `enter` or a click switches, letters filter, `space` (empty filter)
  selects several threads, `ctrl+.` runs an action on them (archive, mark shipped, …), `esc` clears
  the selection, then closes the popup.
- **Code** (`alt+1`): Helix or Neovim on the thread's worktree, at its first change.
  `alt+m` `c` shows the chat beside it, `ctrl+t` a [terminal](/docs/dx/code-tab/#terminals). The editor gets
  every key except codehead's own few; a file an agent edits is locked for that moment. See [the code tab](/docs/dx/code-tab/).
- **Stream**: every message, tool run and question of the thread. Agent text streams in as
  the harness writes it (Claude Code's partial messages, ACP chunks). It renders
  Markdown (tables too) with syntax colors in code blocks. Links open on a click. Scrolled
  up, its last row is a `┄` fold line.
- **Title row**: the thread title, the scroll position (`↑12 · esc: live`).
- **Agents**: above the prompt, on the chat tab only (from 25 rows). A card per
  agent (avatar, name, harness and model, effort, and **working…**, **monitoring…** or **waits on you**) and, on screens 70 columns and wider,
  the tokens box: tokens, cost and context per agent, the last hour as a sparkline, and your
  plan's usage windows. A click on it (or `ctrl+.` → `c`) gives it more rows in its place for the
  details (the stream gives the rows); a click or `esc` folds it again.
- **Prompt**: the bubble at the bottom. `enter` adds a line, `ctrl+enter` sends
  (`⌘enter`, `alt+enter` too; `ctrl+s` never sends). `↑` on the 1st row of an empty prompt walks your
  sent messages. The row below names who gets the message (`→ ada`: the lead, or the
  `@named` agents).

The `messages` setting picks how messages look:

- `bubbles` (default): an agent's turn in a box, its name and time in the top border,
  a wave there while it works. Your messages sit in a bubble on the right, their time in its
  top border, attached files below it.
- `lines`: a name badge, then the agent's text behind a bar in its color. Your messages on the
  right with their time.

A message the host has not taken yet shows `sending…` below it, and `send failed: …` when it
fails. A turn you interrupt ends with a muted **interrupted** note, not an error.

Only what changed is drawn again: a long thread (20k+ rows) redraws in about 10 ms, and an idle
view draws 0 frames.

## Select and copy

Drag over the stream to select: the text goes to the clipboard. A double click takes a word,
a triple click the row, `ctrl+c` copies the selection too. A click on inline code copies it; a
code block has a **copy** button on its top row. Links open on a click.

## Tool runs

The tool calls of an agent between 2 of its messages fold into 1 row per outcome, all in the
same grammar: a verb, what it worked on, the facts, the verdict, the time.

```text
│ ▸ edited     chat/mod.rs, rows.rs and 1 more, 1 deleted      +24 −6        2s
│ ▸ checked    clippy  this block is too nested  2 errors           ✗      2s
│ ▸ looked     through 2 files                                             0s
│ ▸ checked    tests, lint  2,058 passed, by codehead               ✓     20s
```

Only the verdict has a color: `✓` green, `✗` red, `◦` still running. A `✓` or `✗` needs an
exit code codehead saw itself: from its own checks after a turn (the `by codehead` row), or from
the stand-in, which runs `cargo`, `just`, `make`, `npm`, `pnpm`, `pytest` and `go` for the
agents and notes how they ended. That note is a help for reading, not a security border: an
agent can write to it. Words in the output never make a row green. After an edit an
older verdict turns grey.

A click or `enter` opens a row: the diff, the cause of a red check at its line,
the end of an output (`▸ N more lines` opens the rest). A running call shows its time ticking,
and after 3 runs of the same command how long it mostly takes. `ctrl+.` → `o` opens or closes
all of them.

## Thoughts

Some harnesses report what the agent thinks between steps (Claude Code's thinking summaries,
the `agent_thought_chunk`s of ACP harnesses): 1-2 sentences like "cause found, fixing it now".
The `thoughts` setting picks how they show:

- `hidden` (default): 0 rows.
- `folded`: a run counts its thoughts (`5 calls · 2 thoughts · 12.0s`); opened, they sit
  between its calls. Thoughts right before a message are 1 folded line on top of it:

  ```text
  │ ▸ ∴ The timing flake is pre-existing, so I'm retrying the push once.
  ```

  A click opens it.
- `open`: every thought, in full.

`ctrl+.` → `t` opens or closes all thoughts; with `hidden`, it shows them for this view.

## Questions

A permission request or an agent question (Claude Code's `AskUserQuestion`) appears below the
stream with its choices. On an empty prompt: `↑` `↓` move, `1`-`9` pick, `space` picks several
(multi-select), `enter` answers. A click on a choice works too. A question with several parts
asks them 1 by 1.

While its question waits, the agent turns yellow: its avatar, name and messages. Yellow is not
an agent color, so a blocked agent stands out at once.

## Where it works

The row under the prompt names who gets your message, then where the thread works: per
checkout, its repo, the branch now checked out (`⎇`) and `(worktree)` for a linked worktree,
e.g. `in codehead ⎇ task/hotkeys (worktree), site ⎇ main`. It reads `.git/HEAD` every 3 s,
so a branch switch by an agent shows within 3 s.

## Steering

- `esc`: interrupt the running turns after 0.5 s (scrolled up: back to live first).
- `esc esc`: back to the start screen. The thread keeps running.
- `alt+t`: the threads popup. `enter` opens a thread, `esc` or `alt+t` goes back where you were.
- `alt+m` (every screen): the quick commands, `n` in them: a new thread.
- `alt+1`: the editor of the code tab; there `alt+m` `c`: the chat beside it, `ctrl+t`: a terminal. See [keys](/docs/reference/keys/#code-tab).
- `>` **branch**: a copy of the thread, see [threads](/docs/concepts/threads/#branching).

## Notes in the stream

- **Errors** come with what to do next. A usage limit lists the agents on other harnesses or accounts
  that can go on (`@agent` → `→` replace).
- **needs harness**: an agent that cannot do a step on its own harness says so; codehead
  lists the agents on the harness it needs.
