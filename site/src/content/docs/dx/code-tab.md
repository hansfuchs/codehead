---
title: Code tab
description: Edit a file of the thread yourself, in Helix or Neovim, next to the chat.
---

The code tab (`F1`, `alt+1`) is [Helix](https://helix-editor.com) or Neovim inside the thread, on the
files its agents work on. From 160 columns the chat sits right of it.

<figure class="shot">
<a href="/shots/docs-code.webp"><img src="/shots/docs-code.webp" width="1920" height="1080" loading="lazy" decoding="async" alt="The code tab: Helix with src/retry.rs open at the line that changed, the chat with the agent EVA on its right"></a>
</figure>

## Open a line

- `e` in the changes view (`F3`): the file at the line under the cursor.
- `e` in the files view (`F5`): the file at its first changed line.
- `F1` / `alt+1`: the editor at the worktree's first change. In the editor: back to the prompt.

`e` on another file opens it in the editor that already runs.

## Pick the editor

```toml
# ~/.config/codehead.toml
code_editor = "auto"   # auto · hx · nvim · a command · off
```

`auto` takes Helix, else Neovim. It is your own install with your own config. 0 editor yet:

```sh
codehead tools install helix
```

With `off`, or with neither of them installed, `e` opens [your IDE](/docs/guides/ide/).

## Keys

The editor gets every key except codehead's own few: the tabs, the threads, the quick commands.
[The list](/docs/reference/keys/#code-tab).

## What the agent hears

Save the file. Before its next turn the agent gets the files and lines you changed, and reads them
again before it edits them. See [your edits](/docs/concepts/threads/#your-edits).

## Files agents change

Helix does not reload a file on its own. After a turn with edits codehead
says so: `:reload-all` shows the new text and drops your unsaved edits. `e` on a file in the changes
view always opens it as it is on disk, unless it has unsaved edits. Edits an agent makes through
shell commands give no note.

## Helix

### A repo's own config

`.helix/config.toml` and `.helix/languages.toml` in a repo can run commands
as you, and an agent can write them. So the tab names them and waits for your yes, once per repo and
content: a change asks again. It does not look into the scripts they call.

### Colors

Helix wears codehead's [color scheme](/docs/reference/configuration/): the syntax colors of
the changes view, the scheme's accent, bars and menus. A new scheme in the settings recolors a
running Helix; it reads its config again, so what you changed with `:set` is reset. Your own colors
instead: a `theme` line in `~/.config/helix/config.toml`. An earlier version of these docs told you to
add `theme = "base16_terminal"`: remove it to get codehead's colors. A theme in a repo's
`.helix/config.toml` wins too.

### Settings that fit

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

`ctrl+p` is codehead's (the threads). `[keys] sidebar = "alt+t"` in codehead's config gives
it to Helix.

## See also

[Review](/docs/dx/review/) · [Use it with your IDE](/docs/guides/ide/) ·
[Keys](/docs/reference/keys/#code-tab)
