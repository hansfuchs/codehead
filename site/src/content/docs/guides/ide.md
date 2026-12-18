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

Tab 1 (`F1`) of a thread is [Helix](https://helix-editor.com) on the thread's worktree, at its first
change. 0 Helix: Neovim. `code_editor` in the settings picks one, or turns the tab `off`. See the
[keys of the code tab](/docs/reference/keys/#code-tab).

```sh
codehead tools install helix
```

**Files agents change.** Helix does not reload a file on its own. After a turn with edits codehead
says so: `:reload-all` shows the new text and drops your unsaved edits. `e` on a file in the changes
view always opens it as it is on disk, unless it has unsaved edits. Edits an agent makes through
shell commands give no note.

**A repo's own config.** `.helix/config.toml` and `.helix/languages.toml` in a repo can run commands
as you, and an agent can write them. So the tab names them and waits for your yes, once per repo and
content: a change asks again. It does not look into the scripts they call.

**Colors.** Helix wears codehead's [color scheme](/docs/reference/configuration/): the syntax colors of
the changes view, the scheme's accent, bars and menus. A new scheme in the settings recolors a
running Helix; it reads its config again, so what you changed with `:set` is reset. Your own colors
instead: a `theme` line in `~/.config/helix/config.toml`. An earlier version of this guide told you to
add `theme = "base16_terminal"`: remove it to get codehead's colors. A theme in a repo's
`.helix/config.toml` wins too.

codehead never writes to your Helix config. It starts Helix on a copy of it with the theme added, so
an edit of yours counts from the next start of Helix, and `:config-open` shows the copy. These lines
in yours fit the tab well:

```toml
# ~/.config/helix/config.toml
[editor]
color-modes = true              # the mode as a pill in the bar

[editor.auto-save]
focus-lost = true               # alt+1 to the chat saves: agents see your edits

[keys.normal]
F5 = ":reload-all"
```

`ctrl+p` is codehead's (the threads sidebar). `[keys] sidebar = "alt+t"` in codehead's config gives
it to Helix.

## See also

[Configuration](/docs/reference/configuration/) · [Worktrees](/docs/concepts/threads/#worktrees) ·
[Review and checks](/docs/dx/review/)
