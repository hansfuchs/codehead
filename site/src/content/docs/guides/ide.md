---
title: Use it with your IDE
description: Read and decide in codehead, edit by hand in VS Code, Cursor, Zed or JetBrains.
---

codehead does not replace your editor. It opens the right file at the right line in it, and tells the
agents what you changed there.

## Open a file from a thread

`e` on a file in the changes view (`F3`) or the files view (`F5`) opens it in your IDE, at the line
under the cursor. The quick menu (`alt+m`) → **IDE** opens the whole worktree. It opens in the window
that already has the worktree.

```toml
# ~/.config/codehead.toml
editor = "cursor"     # auto · code · cursor · windsurf · zed · idea · a path · terminal
```

`auto` takes the 1st it finds: VS Code, VSCodium, Cursor, Zed, JetBrains. Windsurf: name it.
`terminal` runs `$VISUAL` or `$EDITOR` full screen in codehead.

## Trust the worktrees once

Each thread on a new branch has its own folder, so VS Code would ask for trust each time. Add the
parent folder to its trusted folders once:

```text
~/.local/share/codehead/worktrees
```

## Edit while agents work

Edit between an agent's turns. Before its next turn it gets a note with the files and lines you
changed, and reads them again. An edit you make during a turn counts as the agent's. See
[your edits](/docs/concepts/threads/#your-edits).

## A terminal editor

With Flow, Neovim or Helix installed, tab 1 (`F1`) of a thread is that editor on the thread's
worktree. `code_editor = "off"` turns it off. See the
[keys of the code tab](/docs/reference/keys/#code-tab).

## See also

[Configuration](/docs/reference/configuration/) · [Worktrees](/docs/concepts/threads/#worktrees) ·
[Review and checks](/docs/dx/review/)
