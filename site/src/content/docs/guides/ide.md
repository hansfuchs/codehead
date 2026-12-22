---
title: Use it with your IDE
description: Read and decide in codehead, edit by hand in VS Code, Cursor, Zed or JetBrains.
---

codehead does not replace your editor. It opens the right file at the right line in it, and tells the
agents what you changed there. To edit inside codehead instead, see [the code tab](/docs/dx/code-tab/).

## Open a file from a thread

In a thread, `e` and the quick menu (`alt+m`) → **IDE** open the code tab when Helix or Neovim is
installed. To send them to your IDE instead, set `code_editor = "off"`: `e` in the changes view (`F2`)
and the files view (`F5`) then opens the file at the line under the cursor, the menu opens the whole
worktree. Both go to the window that already has the worktree. On a web artifact in the files
view, `e` opens your browser.

```toml
# ~/.config/codehead.toml
code_editor = "off"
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

## See also

[Code tab](/docs/dx/code-tab/) · [Configuration](/docs/reference/configuration/) · [Worktrees](/docs/concepts/threads/#worktrees) ·
[Review and checks](/docs/dx/review/)
