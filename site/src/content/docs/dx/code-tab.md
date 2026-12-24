---
title: Code tab
description: Write in Helix or Neovim, hand the rest to an agent, and watch its edits live.
---

The code tab (`F1`, `alt+1`) is [Helix](https://helix-editor.com) or Neovim inside codehead. On the
start screen it is open on your checkout: write there, and hand a part to an agent without leaving the
file. In a thread it is on the files its agents work on; the chat and [terminals](#terminals) open beside it when you ask.

<figure class="shot">
<video src="/demo/handoff-code.mp4" poster="/demo/handoff-code.png" width="1920" height="1080" controls muted playsinline preload="none" aria-label="The owner writes code in Helix, selects a function and hands it to EVA in the form beside the editor. They go on in their own file and run the tests in a terminal while EVA works, then watch its edits appear line by line and open the finished file."></video>
</figure>

## Open a line

- `e` in the changes view (`F2`): the file at the line under the cursor.
- `e` in the files view (`F5`): the file at its first changed line.
- `F1` / `alt+1` in a thread: the editor at the worktree's first change. `alt+m` `c` shows
  the chat beside it; `esc` or a click in the editor gives the editor the keys, `alt+m` `c` in the chat hides it.

`e` on another file opens it in the editor that already runs.

<figure class="shot">
<video src="/demo/code.mp4" poster="/demo/code.png" width="1920" height="1080" controls muted playsinline preload="none" aria-label="A click on a line of the diff, e opens it in Helix in the code tab. The owner changes 30 minutes to 15, saves and writes to EVA. EVA saw the edit and moves the test."></video>
</figure>

## Hand off the rest

1. Select the lines you don't want to write (or just leave the cursor there).
2. `alt+m` `c` opens the new-thread form beside the editor. The file, the line and the selected text go
   along; `ctrl+enter` starts.
3. The form closes, your cursor is where it was. The agent works in the background.

The form is the [new tab](/docs/concepts/tasks/) in fewer rows: same draft, same fields. `alt+2` takes
the draft to the full form, `esc` or `alt+1` goes back to the editor; the form stays with your draft. The agent works on
your checkout; pick a new or existing worktree in the branch row if it should not.

Files with unsaved edits: codehead asks first. Save them and start, or go back; nothing starts on a
file the agent would read without your last edits.

## While an agent edits

The bottom row says what the agents on your checkout do.

### Locked files

An agent's 1st edit locks that file in your editor, and only that file. You can still move
in it and open other files; text goes nowhere until it opens. It opens 400 ms after the agent says that it is done
with the file, or when its turn ends, stops, crashes or asks you something.

A lock cannot hang. A file also opens when

- the agent runs a command for more than 3 s: all its files open,
- the agent did not edit it for 30 s,
- it was locked for 2 minutes in this turn. After that the agent needs your yes to edit it again.

`ctrl+enter` in a locked file takes it back at once. The agent then has to ask before its next edit there.

### The agent asks for your file

A file with unsaved edits, or one you are typing in, is yours. The agent waits and the bottom row asks:
`ctrl+enter` saves every file with unsaved edits and lets it go on. 0 answer in 30 s: the agent does the rest first and asks
again. It never writes over your unsaved text.

### Watch it live

`alt+w` follows the agent in your editor: each file it edits opens at the edit, and the lines change in place.

| Key | Action |
| --- | --- |
| `esc` | stop the agents of this thread |
| `enter` | stay in this file |
| type, `alt+w` | back to your own line |

While an agent has a file, Helix starts 0 macros. A rename over the language server can still change
a locked file's text in your editor; that text counts as your unsaved edit and stays.

Locks and the live view need Helix or Neovim. Another command as `code_editor` has neither, nor does
a Helix on a repo's own `.helix/config.toml`.

### Take it back

`> undo` in the thread takes back the agents' last turn, and keeps your own lines. See
[undo a turn](/docs/dx/review/#undo-a-turn).

## Terminals

`ctrl+t` opens a shell beside the editor, in the checkout's top folder, and goes back to your file. It is
your `$SHELL` with your own config. The terminals belong to the checkout: a thread with its own worktree
has its own, threads on the same checkout share them.

- `alt+m` lists them: a number goes there, `+` starts one, `/` tiles one next to it, `x` ends it, `t` hides them all.
- Two rows below: its text into the chat as a draft, all its output in the editor.
- `alt+m` `p` moves them from the right to the bottom of the screen. Under 98 columns they are at the bottom.
- The top bar counts them. `✕ 1 failed` there: a command failed while you did not see it; a click goes to it.

9 per checkout, 10,000 lines each. They end when you quit codehead; the quit line names what still runs.
[All keys](/docs/reference/keys/#terminals).

### Exit codes in bash and zsh

fish 4 reports how a command ended by itself. bash and zsh need these lines, else codehead shows only
what runs:

```bash
# end of ~/.bashrc
codehead_end() { local code=$?; printf '\e]133;D;%s\a' "$code"; return "$code"; }
PROMPT_COMMAND="codehead_end${PROMPT_COMMAND:+; $PROMPT_COMMAND}"
PS0='\e]133;C\a'"$PS0"
```

```zsh
# end of ~/.zshrc
codehead_start() { printf '\e]133;C\a' }
codehead_end() { printf '\e]133;D;%s\a' $? }
preexec_functions+=(codehead_start)
precmd_functions=(codehead_end $precmd_functions)
```

### Keys that clash

In the code tab codehead takes `ctrl+t`. Neovim goes back from a tag with it (insert mode: indents), `fzf`
finds files with it in bash and zsh, zellij opens its tab mode. To keep it for them, set another key:

```toml
# ~/.config/codehead.toml
[keys]
terminal = "F7"
```

A `git push` here waits for an agent's push in the same checkout, because codehead puts its own `git` first
in `PATH`. A shell config that puts another folder with `git` in front turns that off.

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

The editor gets every key except codehead's own few: the tabs (`F1`-`F5`, `alt+1`-`alt+5`, on the start
screen `1`-`4`, as on every other tab), the terminal (`ctrl+t`), the threads, the quick commands.
[The list](/docs/reference/keys/#code-tab).

## What the agent hears

Save the file. Before its next turn the agent gets the files and lines you changed, and reads them
again before it edits them. See [your edits](/docs/concepts/threads/#your-edits).

## Files agents change

codehead reloads a file an agent changed in Helix and Neovim, once you are in normal mode and did not
type for a moment. A file with unsaved edits stays as it is. Edits an agent makes through shell
commands reload too, but they do not lock the file first.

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

codehead never writes to your Helix config. It starts Helix on a copy of it with the theme and a few
keys for itself (`ctrl+alt+shift+F2`-`F12` and arrows) added, so
an edit of yours counts from the next start of Helix, and `:config-open` shows the copy. These lines
in yours fit the tab well:

```toml
# ~/.config/helix/config.toml
[editor]
color-modes = true              # the mode as a pill in the bar

[editor.auto-save]
focus-lost = true               # alt+1 to the chat saves: agents see your edits
```

`ctrl+p` is codehead's (the threads). `[keys] sidebar = "alt+t"` in codehead's config gives
it to Helix.

## See also

[Review](/docs/dx/review/) · [Use it with your IDE](/docs/guides/ide/) ·
[Keys](/docs/reference/keys/#code-tab)
