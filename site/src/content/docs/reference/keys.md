---
title: Keys
description: The keys of each screen.
---

`codehead help all` prints the full list, `codehead help <command>` 1 command. ⌘ keys need a terminal with the kitty keyboard protocol.
`alt+t`, `alt+m` and `>` are the defaults of the settings `[keys] sidebar`, `quick` and `command`
(a key codehead binds to something else is refused). `ctrl+p` and `ctrl+i`, the older keys, still
work while the setting is not set (`ctrl+i` outside the editor). A key set to the other's default swaps the
2; both set to 1 key: the threads get it, the quick commands keep a default (every footer names the real keys). `tab` walks the regions of every screen (the focus);
the arrows walk inside a region (fields, rows, a row of tabs).

Rules on every screen:

- 1 key, 1 meaning. A letter key never acts with `ctrl` / `alt` / `⌘` held (`alt+P` never pushes).
- The same keys everywhere: `tab` / `shift+tab` the next / previous region, `ctrl+.` the actions
  of the thing in focus (the context menu), `alt+t` the threads, `alt+m` the quick commands, `e` the code tab (or your IDE) at the thing,
  `d d` delete, `r` read again, `enter` act / edit.
- `esc` goes 1 level back. It never saves. Edited text goes only on a 2nd `esc` within 2 s.
- Outward or destructive keys ask first: a 2nd press (`d d`, `S S`, `enter enter`) or a yes / no box.
- `ctrl+f` searches (a list, the chat, the settings): the same box everywhere, its place and the count on top, the query below; its keys are in the footer. In a list `esc` clears the text first, then leaves the search. `r` reads it again, `ctrl+d` puts a thing back to its default.
- `ctrl+k` belongs to the text fields (delete to the end of the row), never to a screen.
- `q` never quits.

## Everywhere

| Key | Action |
| --- | --- |
| `alt+t` | the threads: `↑↓` a thread, `enter` opens it, letters filter (on the start screen `ctrl+f` does, letters run the actions), `ctrl+.` has its actions. A popup over every tab, in a thread and on the start screen: `↑` from the 1st thread goes to its filters (repo, show, space, status), `←→` switch the repo; `esc` or `alt+t` closes it, the keys go back where they were (the editor, the prompt, the view); `alt+m` switches to the quick commands |
| `alt+m` | the quick commands: each with its letter (`n` new thread, `h` home, `,` settings, `u` notifications, `b` the threads popup; in a thread: `e` IDE, `i` interrupt, `y` yazi, `w` sandbox access, `a` agents box), then the keys of the part of the screen that has the keys now. `↑↓` `enter` or a letter runs, `esc` / `alt+m` closes |
| `alt+1` / `F1` | the code tab, the keys in its editor |
| `ctrl+n` (setting `[keys] notifications`) | notifications, from everywhere; in the editor only as an `alt` key, e.g. `notifications = "alt+n"` (`ctrl+n` is the editor's: there `alt+m` → `u`, or a click on the counts in the header): questions, blocked agents, sequence gates, errors, usage limits, PR conflicts / failed checks / comments, `@owner` mentions, context ≥ 90 %, threads done, `system` (a missing tool: `enter` copies the command that fixes it) (`↑↓` move, `enter` jump to the event, `x` mark seen, `esc` close). The header shows the counts; a note goes once its event was on screen for 1 s |
| `tab` / `shift+tab` | the next / previous region: the focus key. Start screen: the tabs row ↔ the tab's content (settings: its sub-tabs too; the merge tab: the list → the open PR → its prompt). Thread view, as they lie on screen: the agents box (chat tab) → the view (changes: the source control panel → the repo tabs → the review) → an open question → the chat's rows → the prompt → the 1st again. The menu: its tab bar → tab groups → list. A dropdown of the prompt and shell mode keep `tab` (it completes). `↑` `↓` walk the fields |
| `ctrl+.` | the context menu: the actions of the thing in focus (a line, a comment, a file, a commit, a PR stop, an agent, a card, the prompt), each with its letter (the letter runs the row; the actions with 0 key of their own live only here); beside / above / below the thing, never over it (the panel's: right of the panel). `↑↓` `enter`, `1`-`9`, a row's key; an outward row: `enter enter`. `shift+F10` and the menu key: the same, in any terminal (`ctrl+.` needs the kitty keyboard protocol) |
| `F1`-`F4`, `alt+1`-`alt+4` | start screen: the tabs code, new, merge, settings (macOS: Option as Meta) |
| `ctrl+←` `ctrl+→`, `alt+←` `alt+→` | word jumps in a text field |
| `esc` | 1 level back: never saves, never drops edits unasked (edited text: `esc` again within 2 s) |
| `ctrl+z` / `ctrl+shift+z`, `ctrl+y` | undo / redo in any text field (`⌘z` / `⌘⇧z`) |
| `ctrl+c` | the selection: copy; else 2× within 1 s: quit (the only quit key; menu → quit codehead too). It never clears a field |

## Code tab

The editor (setting `code_editor`: Helix, Neovim, a command) gets every key, `esc` and `tab`
too. codehead keeps only:

| Key | Action |
| --- | --- |
| `alt+1` / `F1` | the keys back to the editor; the chat and the terminals stay beside it |
| `ctrl+t` (setting `[keys] terminal`) | from the editor to its [terminal](/docs/dx/code-tab/#terminals) and back. The 1st press starts one |
| `alt+m` | the menu: `c` the chat (start screen: the new-thread form, with the file and the selected lines), `t` the terminals, each: show, go to, hide; the [terminals](#terminals); `m` or `alt+m` again: the quick commands. Another letter runs its row of the quick commands. `alt` may still be down: `alt+t` in the menu is `t`. The quick commands on `c` and `t`: `alt+m` `m`, then the letter |
| `alt+w` | while an agent edits on this checkout: watch its edits live, again: back to your line. In the live view: `esc` stops the agents, `enter` stays in this file, typing goes back to your line |
| `ctrl+enter` | the bottom row asks for a file: save it, the agent goes on. In a [locked file](/docs/dx/code-tab/#locked-files): take it back |
| `alt+2`-`alt+5`, `F2`-`F5` | another tab, as everywhere (start screen: `alt+2`-`alt+4`, `F2`-`F4`) |
| `alt+t`, `ctrl+p` | the threads popup (`esc`: back to the editor). `ctrl+p` goes to the editor once `[keys] sidebar` is set, also to `"alt+t"` |
| `esc esc` (within 0.5 s) | in a thread: back to the start screen. The editor gets both `esc` and keeps running |

In the editor `esc` and `tab` are its own. The bottom row names who has the keys (`EDITOR`,
`THREADS`) and the way out.

- A terminal that keeps `alt+digit` for its own tabs: use `F1`-`F5`, and the quick commands for the rest.
- macOS without Option as Meta: set both keys, e.g. `sidebar = "F7"` and `quick = "F8"`.
- `e` on a file opens it at its line in the running Helix or Neovim. Helix: codehead types `:open`
  into its prompt, so `:` must be Helix's own key; a file with unsaved edits stays as it is.
- `ctrl+z` in Helix does nothing: codehead brings it back at once.
- A repo with its own `.helix/` config: the tab asks before Helix starts, `alt+1` (start screen:
  `enter`) allows it. See [a repo's own config](/docs/dx/code-tab/#a-repos-own-config).

### Terminals

In a terminal every key goes to the shell, `esc`, `tab` and `ctrl+c` too, except the ones above and:

| Key | Action |
| --- | --- |
| `shift+pgup` `shift+pgdn` | scroll; typing goes back to the end |
| `alt+m`, then `1`-`9`, or `↑` `↓` `enter` | go to a terminal. If the terminals are shown, each one shows on the way; `esc` leaves all as it was |
| `alt+m` `+` / `/` | a new one / a new one as a tile next to this one |
| `alt+m` `x` | end the one under the cursor (asks if something runs in it). Cursor elsewhere: the 1st `x` puts it on the current one |
| `alt+m` `p` | at the right / at the bottom |
| `alt+m` `t` | hide the terminals; what runs in them goes on |
| `alt+m`, row "text to the chat" | its selection, else the lines on screen, as a draft in the chat or the form. Never sent |
| `alt+m`, row "output in the editor" | its whole output as a file in the editor |

Drag to select: copied on release. Drag the panel's edge: its size.

## Start screen

| Key | Action |
| --- | --- |
| `ctrl+s` | new tab: save the task as a draft for later, start over |
| `d d` | drafts dropdown: delete the draft |
| `↑` `↓` | the fields: drafts, prompt, title, repo, space, branch, options, issue, access, devices, agents, notes (`↑` on the prompt's 1st row) |
| menu → reset | new tab: reset the branch row, notes and context (asks first) |
| `@` / `>` | agents (cards by harness) / commands dropdown in the prompt |
| `ctrl+.` → sequence | agents field: the sequence of the card under the cursor (the sequences, `→` its steps: the start step); the card shows it under its effort row. A sequence picks the agent. The repo's last sequence: the lead's default |
| `enter`, `space` | the **branch** row: the list of places |
| `enter` | the **repo** row: the repo picker (a repo not on disk gets cloned at the start) |
| `←` `→` | the threads popup: the previous / next repo (menu → filter by repo: the dropdown); on a chain's row: `→` unfolds its threads, `←` folds them |
| `a` · `u` · `o` · `s` · `x` · `e` · `d` | the threads popup: archive · unarchive · mark open · mark shipped · unmark · edit · delete (a yes / no box); `space` picks several, `enter` opens |
| `backspace` | issue / notes picker: the issue off / the note out |
| `ctrl+v` | paste a clipboard image |
| `enter` / `space` | settings: edit the row (`enter` again saves it to the file, `esc` drops the edit) / its next option, saved at once |
| `m` / `ctrl+r` | settings: only the rows that are not on their default / read the file again |
| `esc` | agent form with edits: asks first |
| `a` / `enter` / `d d` | settings, an open list (path aliases: menu → add path alias too): add / edit / remove an entry |
| `ctrl+d` | settings: the row back to its default, saved at once (a list: `d d` per entry) |
| `ctrl+f` | settings → mcp servers, notes, threads, agents, sequences: search the list; the other settings: a search over all of them (`↑` `↓` a result, `enter` goes to it, `esc` clears the text, then back) |
| `u` · `U` · `x` · `z` | settings → agents, on a card with `↑ 5.6`: upgrade this agent to the newer model · every agent shown · skip this version · undo the last upgrade |
| `n` · `R` · `d d` | settings → shortcuts: new · rename · delete; `enter` edits the text, `ctrl+s` saves |

## Spaces

With 1 [space](/docs/concepts/spaces/) or more:

| Key | Action |
| --- | --- |
| `←` `→` on the row `space` | the threads popup, the merge tab, settings → agents: the space filter (all, each space; agents: `any space` too). 1 pick per session, the same everywhere |
| `↑` from the 1st card | the status row, then the row `space`, then the tabs: the same order on every tab (a row that is not there is skipped). `↓` goes back down |
| `←` `→` on the row `space` of the new tab | a repo in 0 space: pick its space; `enter` on `+ new space`: the new space form |
| `←` `→` on the agent form's rows `space`, `subscription` | the agent's space (each space, `any space`) and its subscription there |
| `↑` `↓`, `enter`, `d d` | settings › spaces rail: a space, open it, delete it (refused while threads use it) |
| `↑` `↓` | a space's page: the rows; each row's hint bar names its keys |
| `enter` | a space's page: edit the row (an input), add a folder, `+ Claude Code` / `+ Codex`: sign in; the form: `save`, `cancel` |
| `d d` | a folder or a subscription: out of the space (the account stays signed in) |
| `r` | a subscription: renew its sign-in |
| `esc` | a space's page: back to the rail; the form: cancel (its sign-ins dropped, 0 file) |

## Thread view

| Key | Action |
| --- | --- |
| `ctrl+enter` | send (`⌘enter`, `alt+enter`); `ctrl+s` never sends |
| `enter` | new line; a question open: answer |
| `!` (1st char of the prompt) | shell mode (`! ` with a space): `enter` runs the command (`$SHELL -c`, max. 120 s) in the shell dir; the thread shows its output and dir, your next message takes them to the agents |
| shell dir | the thread's checkout with the most line changes (uncommitted + commits since the thread began); your pick stays per thread. `cd DIR` alone (0 `&&` `;` `\|`) sets it, 0 command run |
| `↑` `↓` (shell mode) | the thread's shell commands, newest first, like a terminal; `↓` below the newest: back to your draft |
| `↓` (shell mode, on your draft) | edit the shell dir (`in …` below the prompt): a dropdown of its dirs as you type, `tab` completes, `enter` sets it, `esc` / `↑` back to the prompt |
| `ctrl+.` → search the shell history (shell mode) | search the thread's commands and your shell history (fzf, else a built-in fuzzy filter): the best match at the bottom, right above the prompt; `↑` / `ctrl+r` worse matches, `↓` better ones, `enter` / `tab` / a click take it, `esc` closes |
| `↑` `↓` | a question open: its choices; else sent messages (an empty prompt too: shell commands only in shell mode) |
| a path (`src/`, `~/x/`, `/usr/`) | a dropdown of that dir's entries; a name with a space gets a `"` in front (a file: one after it too), the dropdown goes on inside the quote |
| `#` | a dropdown of your [shortcuts](/docs/dx/shortcuts/), a 2nd box with the text: `↑` `↓` preview it in place, `tab` / `enter` take the text; a `#name` left in the prompt expands on send |
| `>sub <task>` | a [sub-thread](/docs/concepts/threads/#sub-threads) does the task (0 history, same checkout); the thread waits for its result. Sub-threads row: a click opens the box, `d d` stops one |
| `1`-`9`, `space` | a question: pick (several: toggle); letters: the **Other** answer |
| a new question | takes the keys only on an empty prompt after 1 s of 0 keys; else it waits for `shift+tab` (the region above the prompt; 0 typed key answers it by surprise). `tab` with an `@` / `#` / path dropdown open: completes there |
| `←` `→` | a question with several parts: previous / next part |
| `esc` | back to live, else interrupt the running turns (after 0.5 s: a 2nd `esc` in time means back) |
| `esc esc` | back to the start screen |
| `shift+tab` from the prompt, a right-click on a row | the chat's rows have the keys: `↑` `↓` a row (in an open one its parts and links), `enter` opens or follows a link, `w` what ran instead of what came out, `e` the file at its line in the code tab, `y` copy, `n` / `N` the next / previous red row, `esc` back to the prompt |
| `[` `]` (chat, empty prompt) | the previous / next thread of the thread's [chain](/docs/concepts/threads/#chains) |
| `ctrl+c` | the prompt's selection: copy; else twice within 1 s: quit (the prompt keeps its text) |
| `ctrl+.` → `o` / `t` / `c` | open / close all tool runs · all thoughts (hidden: show them) · the tokens box |
| `ctrl+.` → send / dismiss the new comments | prompt: new comments on the thread's issue, to the lead or away, see [issue trackers](/docs/guides/issue-trackers/#new-comments) |
| `ctrl+.` → `r` | after a plan-limit offer: the offered agent on another harness takes over (⇄ replace), see [plan limits](/docs/concepts/models/#plan-limits) |
| `ctrl+.` → `i` | interrupt the running turns |
| `ctrl+.` / menu → IDE on the worktree | the code tab; 0 editor for it: the IDE (setting `editor`) on the thread's worktree, the window that has it open, else a new one (several repos: a picker) |
| `pgup` `pgdn`, `shift+↑↓`, wheel | scroll the stream |
| `F1`-`F5`, `alt+1`-`alt+5` | code / changes / chat / merge / files (the view bar on the top row), the keys go with it. The editor keeps `F2`-`F5`: use `alt+2`-`alt+5` there |
| `ctrl+.` → `\` | changes view: the chat on its right on / off (from 160 columns; on by default) |
| `ctrl+f` | the search box above the prompt: the chat's messages, notes, shell, tool calls; `enter` / `↑` the next older match, `shift+enter` the next newer one (both wrap), `↓` the agents (with 2 or more; `←→` or a click: only its messages), `esc` closes. Another view: its search |
| `tab` → the agents box, a click on an agent | the agents box (above the prompt, chat tab) has the keys: `←` `→` an agent, its menu right above its name (a click on a row runs it, a click on the agent again or out of the menu closes it): `sequence` (that agent's sequence box), `remove` (`d d`, or `enter` twice), `replace with` (an agent off the thread takes over, its sequence too); `1`-`3` pick a row, `esc` / `tab` back to the prompt |
| agents box → sequence, `> sequence` | an agent's sequence box: the steps (`s` skip, `j` jump, `c` change, `e` edit, `d d` remove); no sequence: the sequences to pick. `> sequence`: the agent a message goes to |
| a sequence wait | a gate (approve or an outcome), a loop at its max (1 more round, move on): a question in the picker under the stream, after the agents' questions. It never takes the keys: write in the prompt, `ctrl+enter` sends it as a message (the wait stays); `shift+tab` then `1`-`9` / `↑↓` `enter` answers, the prompt's text goes along as your note. An outcome back to a step needs that note; `reply` sends the prompt's text, the wait stays |
| menu → yazi, files view `ctrl+.` → yazi | yazi (full screen) on the worktree; a picked file goes into the prompt as its path |
| `d d` | subagents / monitors box: stop the subagent / end the watch; another key closes the box and acts as usual |

## Changes view

The classifier (setting `classify`; empty: the 1st installed harness on its side model;
Claude Code or Codex) sorts the files into levels: critical (security, money, important
business logic), high, medium, low. The same call groups the files that do 1 thing, in reading
order, with a title + why per group and a why per file. It runs in the background (`classifying…`),
1 call per set of paths (`threads/<id>/rank.json`); without it (or while it runs): path rules.

The branch's changes against its base (merge-base with `origin/<default>`; on the default
branch: uncommitted only). 0 uncommitted changes with commits on the branch: the review shows
**all changes** by itself (new uncommitted changes take it back; closed, it stays closed until
the branch is clean again). 1 box per file, by level, then in review order: schema / API, logic,
config, UI, docs, tests, generated (folded: 1 line). Side by side from 170 columns. A reviewed
box folds; if its diff changes later, it shows `updated`. The summary row and the filter (fuzzy,
by file name and diff content, best hit first) stay on top; a box's head (and its why) stays
under them until the box scrolls past.

The source control panel on the left (`←` from the review gives it the keys): the commit message on top,
then staged, changes (the uncommitted files, by level, `U` `A` `M` `D` `R` per file), comments
(open by severity, resolved), the stash and the commits.
Labels out of view stick to the top / bottom edge; a click on one scrolls to it. Under 160 columns:
the prompt below the review, 0 chat (`alt+3` shows it). A message
from the changes view takes the selected lines and the picked comments (`space` on a comment) along,
once: "stage only these", "work on c3". 0 comment goes along unpicked; an agent reads all of them
with the MCP tool `review` (op list) when you ask it to.

Comments, as on GitHub: each has an id (`c3`), an author (`you`, `@REGI`) and a state, open or
resolved. Agents resolve the comments they addressed (MCP tool `review`, op resolve, with a note) and
a reviewer re-opens one whose fix does not hold. A comment on a file with 0 uncommitted changes
(committed or reverted) resolves itself (`✓ @codehead`). A resolved comment leaves the file
view; the panel's RESOLVED lists it with who resolved it (`✓ @REGI`). The panel lists the
comments of the checkout in view; the open comments of another checkout (an agent's linked
worktree) are 1 row, `↗ 3 open in <worktree>`: `enter` goes there.

The stash: lines or files out of the worktree, each with the patch that puts them back (not a git
stash). The agent that wrote the lines names the entry (MCP tool `stash`, op name). `↺` restore: the
agent applies the patch at the lines' place (`git apply`, else `git apply -C1`) and asks you on any conflict (`stash` op restored ends
the entry). `✕` remove one, `✕ clear` all (both ask first).

The commits section at the bottom of the panel: "all changes" (a branch: its changes against
`origin/<default>`, commits + uncommitted, in the review with comments and reviewed marks; 0 git
step), then the branch's commits, unpushed first (`●`, not on
the branch of the same name: `@{u}` when it has that name, else `origin/<branch>`), then pushed (`○`), newest first, the 50 newest at
most. `enter` / click on a commit: its files in the review (`◆`), read only: moving, folding, the
filter, `r`, `ctrl+.` → `w`; 0 IDE (the worktree file may differ), comment, reviewed mark or git step; `esc` brings the uncommitted changes back (a clean checkout: all changes stay open).
The shown commit lists its files under it in the panel (`A` `M` `D` `R`; the review's file in
accent): `enter` / click / `→` on one puts the review on its box, the keys go there; the
files hide again when the commit is no longer shown (`esc` in the review, another commit, `←` on
the commit). `ctrl+.` → uncommit
uncommits the picked unpushed commits (else the commit under the cursor): they leave the history,
the later commits get replayed on top, the files stay as they are (their changes show uncommitted,
the staged changes stay staged), the commits' messages go into the empty commit message box. A
later commit's change that conflicts with the change taken out leaves the history too (the toast
names each file). Pushed commits, merge commits in the range and a stopped rebase: 0 uncommit.
The old HEAD stays at `refs/codehead/uncommit/<thread>` (with a reflog: older uncommits too); `git reset --mixed` on it undoes it (the staged changes go unstaged).

| Key | Action |
| --- | --- |
| `j` / `k` | next / previous hunk (a box head counts: a new file has 0 hunk) |
| `ctrl+↓` / `ctrl+↑` | 1 file down / up (the box head; its border lights up) |
| `↑` `↓`, `pgup` `pgdn`, `g` `G` | move the cursor (`↑` `↓`: 1 line) |
| `space` | select the line on / off, the cursor goes 1 down (lines apart are fine); `esc` clears |
| click | the cursor there (a right click: its context menu too); the wheel scrolls 3 rows |
| `s` | stage: the selected lines (a part of each file: `git apply --cached`); 0 selection: on a box head the file, on a diff row its hunk (box head: `●` staged, `◐` a part) |
| `u` | unstage: on a box head the file, on a diff row its hunk |
| `z` | stash the selected lines (out of the worktree, into the panel's stash) |
| `v` | reviewed on / off: on a hunk, that hunk (`✓` on its head; the cursor goes to the next hunk), once every hunk is: the file (it folds); on a box head, the whole file. A hunk that changes later loses its mark, the others keep theirs |
| `enter` | on a file: fold / open its box |
| `←` | the keys to the panel |
| `ctrl+f`, click | the search: type, `enter` jumps to the 1st hit, `esc` clears the text, then leaves |
| `e` | edit in the code tab: at the 1st selected line, else at the line under the cursor (a removed line: where it was). 0 editor for the tab, or another checkout: the IDE (setting `editor`), the window that has the worktree open, else a new one (VS Code family, Zed, JetBrains); `terminal`: full screen in codehead's terminal, back on quit |
| `y` | yazi on the file, to rename or delete it (a deleted file: its folder; full screen, back on quit) |
| `ctrl+.` → `w` | side by side / unified |
| `r` | read git again (it also does when the checkout changes) |
| `ctrl+.` → classify again | the classifier again (setting `classify`) |
| `c` | comment on the selected lines (else the line under the cursor): a modal shows the lines per file (`alt+↑` `↓`, the wheel: scroll them), `ctrl+enter` adds it to the batch, `esc` closes (typed text: `esc` again within 2 s) |
| `enter` on a comment | a folded comment: unfold; else edit it in the modal (0 text: deleted) |
| `d d` | delete the comment / reply (or dismiss the finding) under the cursor |
| `space` on a comment | pick it: the next prompt takes it along (once) |
| `v` on a comment | resolved (it leaves the file view) |
| `ctrl+.` → `C` | the comment (`ctrl+.` → every comment: all): 1 row (`+n lines`) / its whole text |
| `ctrl+enter` (`⌘enter`, `alt+enter`) | send the open comments not sent yet as 1 message to the lead (`id [severity] file:line by author`: text each); they stay open until resolved |
| `m` | the commit message (panel): `ctrl+g` drafts it from the staged diff (setting `rank` model), `ctrl+enter` commits (the keys go back to the review: panel `ctrl+.` → `p` `p` pushes), `esc` leaves it |
| `tab` → the repo tabs, `↑` on the 1st row | the repo tabs (several checkouts): `←→` a checkout |
| panel `ctrl+.` → **ship** | the ship steps valid now, each with its state and its letter (`p` push, `t` push up to the picked commit, `b` fetch + rebase, `o` / `O` the agents open the PR / a draft, `g` push + `gh pr create`, `u` update the PR, `i` its description, `M` merge, `l` the CI log, `f` the whole ship; outward: the letter twice), right of the panel; `↑↓` `j` `k`, `enter` runs, an outward step asks first (`enter enter`), `esc` closes. Steps: push (`git push -u origin HEAD`, `n ahead`) · push up to the newest picked commit (its older unpushed commits go along; a question lists them first) · fetch + rebase on the base (`origin/<default>`, `n behind`) · push + open the pull request (`gh pr create --fill`) · merge the PR when its checks pass (`gh pr merge --squash --auto`, `✓ ✗ ●`) · CI failed: the latest failed run's log (last 150 lines) to the agents of your last message. A rebase stopped on conflicts: only its steps: the agents resolve · continue · abort |
| `ctrl+.` → `V` | the reviewer (setting `review`) reads the uncommitted diff (not in a commit or "all changes"): findings show under their line (`⚠ severity · title`) |
| `B`, `ctrl+.` → `B` | the benches base vs branch now, in the background: the ones the change makes due, else every bench of `.codehead/bench.toml` |
| `c` | on a finding: into the comment batch (`ctrl+enter` sends it) |
| `tab` / `shift+tab` | the next / previous region (the panel, the repo tabs, the review, an open question, the prompt) |
| `ctrl+.` | the actions of the row under the cursor (above / below it) |

In the panel:

| Key | Action |
| --- | --- |
| `j` / `k`, `↑` `↓` | move the cursor (`↑` on the 1st row: the commit message) |
| `g` `G`, `home` `end`, `pgup` `pgdn` | the 1st / last row |
| `←` | on a label: fold; on a row: to its label; on the shown commit: hide it; on a commit's file: to its commit |
| `→` | the keys to the review, at the row: a file, a comment, a commit, a commit's file |
| `[` / `]` | the previous / next section |
| `space`, `shift+click` | pick files, unpushed commits, comments (comments: for the next prompt) |
| `v` | on a comment: resolved / open again |
| `ctrl+.` | right of the panel: the actions of the row under the cursor (uncommit, clear the stash, …), then under **ship** the ship steps |
| `s` | stage the picked files (staged section: unstage) |
| `z` | stash the picked files (whole) |
| `enter` | on a label: fold / open. The keys go to the review: on a comment: jump to it, its whole thread open; on a file: jump to it; on a commit: its files in the review (read only, `esc`: back) |
| `d d` | delete the comment / remove the stash entry |
| `enter` (stash entry) | restore the stash entry (its agent) |
| `e` | the file / the comment's line in the code tab (or your IDE) |
| `y` | yazi on the file, to rename or delete it (a deleted file: its folder; full screen, back on quit) |
| `m` | the commit message |
| `esc` | clear the picks |

## Files view

The files the thread's agents wrote or edited (their Write / Edit calls), the home repo's
notes of the thread (`thread: <id>` on line 1), **repo files** (every other file of the work
dir's repo, tracked or untracked and not ignored, by path; the filter matches their names) and,
last, the attachments of your messages (`[Image #1] image-1.png`), newest first; from 160
columns the chat sits right of the files, as in the changes view; a preview right (Markdown rendered, code in syntax
colors). Images (png, jpeg, gif, webp, heic) and a pdf's page 1 are drawn as images in
Ghostty, kitty, Rio, iTerm2, WezTerm and sixel terminals (setting `previews`; 0 in tmux, zellij, screen). A
click on an attachment's marker or `📎` row in the chat opens this view on it.

| Key | Action |
| --- | --- |
| `j` / `k`, `↑` `↓` | pick a file |
| `ctrl+f` | search (fuzzy, names and content) |
| `g` `G`, `home` `end`, `pgup` `pgdn` | the 1st / last file |
| `space` / `b` | the preview 1 page down / up (the wheel over it: 3 rows; over the list: the next / previous file) |
| `enter` / `y` | the file's path into the prompt / copy it |
| `e` | edit the file in the code tab or your IDE (its 1st changed line) |
| `ctrl+.` | yazi on the file (0 files: on the worktree; full screen; codehead's own yazi config, themed from the palette), copy the file's path |
| `r` | read the list again |
| `S S` | share: commit the thread's home repo files (only those paths, message `notes: <title>`), push when the branch has an upstream |
| `tab` / `shift+tab` | the next / previous region (the prompt) |

## Pull request list

The start screen's merge tab: the pull requests of the GitHub account
(`gh`) and the GitLab account (`glab`), 1 flat list, the latest activity first. The owner's own
PRs, the PRs that involve them, the PRs of the repos of their account and orgs. A repo with 0 PRs
never shows.

Filter lines over the list, each with 1 pick:

| Line | Choices |
| --- | --- |
| provider | all, GitHub, GitLab (only with both CLIs logged in) |
| owner | personal (the own account), each org with PRs (the latest activity first), other (repos of others), all |
| scope | mine, assigned to me, review requested, involves me, all |
| state | open (drafts too), merged, closed, all |
| repo | all, the repos of the picked owner, each with its PR count |
| author | all, the authors of the PRs the lines above keep |
| updated | 2 date fields, `from` and `to`: the PRs with their last activity in that window of days (both days count, local time); `any`: 0 limit on that side |

With codehead [spaces](/docs/concepts/spaces/), a row `space` stands above these lines: a PR
belongs to the space that lists its GitHub owner; `↑` from the 1st line reaches it, `↓` goes back.

A row: state, repo, number, title, author, review (`✓` approved, `±` changes requested, `◷` a
review waits), time since the last activity, the PR's thread. The picks stay for the next start.
An org with SAML SSO needs its own grant for `gh` (`gh auth refresh`): the head of the list names
such orgs.

A thread's merge view has the same list with the thread's PRs only: every owner and state, the
owner as the author (0 own PR: every author), 0 scope line, a filter line only with 2 choices or
more. Its picks never go to the disk.

A terminal 130 columns wide or more (the start screen's merge tab): the list stays left of the
open pull request as a sidebar of 60 columns: 2 rows per PR, a mark on the open one, each scope
as its 1st word (`assigned`, `review`, `involves`). The latest PR is open from the start, the
list has the keys: `tab` (or `enter` on a PR) gives them to the PR, `shift+tab` / `esc` back to
the list.

| Key | Sidebar |
| --- | --- |
| `Enter`, a click on a PR | open the PR right of the list, the PR has the keys |
| `Esc` in the PR | the list has the keys again, the PR stays |
| a click on the list, on the PR | that side has the keys |

A narrower terminal: the list or the PR. `Enter` (a click on the picked row) opens, `Esc` goes
back to the list.

| Key | Action |
| --- | --- |
| `↑` `↓`, `j` / `k` | the previous / next PR (the PRs have the keys first); `↑` on the 1st PR: the filter lines; there: the previous / next line, `↑` on the 1st line: the tab row |
| `←` `→` | the previous / next choice of the filter line (in the PRs: of the state line) |
| `enter` | open the PR (a GitLab merge request: in the browser); on a filter line: back to the PRs; on a date field of the line `updated`: the date picker |
| `backspace` | on a date field: 0 day (`any`) |
| `g` `G`, `home` `end`, `pgup` `pgdn` | the 1st / last PR |
| `r` | read the list again |
| click | a choice: pick it; a date field: its date picker; a PR: move there; the current PR: open it |

The date picker: 1 month as a calendar under its field, the week from Monday, today in the
accent color. A window that ends before it starts becomes 1 day: the picked one. The window
filters the PRs of the last read (the list reads no older PRs for it).

| Key | Action |
| --- | --- |
| `←` `→`, `h` / `l` | the previous / next day |
| `↑` `↓`, `k` / `j` | the previous / next week |
| `pgup` `pgdn`, the wheel | the previous / next month |
| `<` `>` | the previous / next year |
| `enter`, a click on a day | pick the day |
| `t`, a click on `today` | pick today |
| `backspace`, a click on `any` | 0 day: 0 limit on that side |
| a click on `‹` `›` | the previous / next month |
| `esc`, a click beside the picker | close, the field keeps its day |

## Merge view

The thread's pull requests (`alt+4`), or a pull request of the start screen's merge tab (`F3`).
The top row: the state of the last read. Then the stops: title, labels, the merge box (status,
update, merge), checks, and the views row with 3 views: **comments**
(the default), **description**, **changes** (the PR's diff: the changes view, read only, the
views row on its top). A comment thread is 1 panel on the background of a file box, each
panel 84 columns wide at most (text: 80 columns), replies 2 columns in, the thread in focus
with an accent edge. Dates are absolute (`2026-11-29 14:05`). The headings of a description
or a comment have the accent color.

| Key | Action |
| --- | --- |
| `j` / `k`, `↑` `↓` | the next / previous stop. A stop taller than the view (a long comment, the description): they scroll it by a row first |
| `pgup` `pgdn` | 6 stops up / down. A stop taller than the view: 10 rows first |
| `g` `G`, `home` `end` | the 1st / last stop |
| `←` `→` | along a row (the merge box, views, checks) |
| `enter` | act on the stop: edit the title / the description, the status menu (a PR of another author: approve, request changes with a text), add a label, a comment; on the views row: into the view |
| `space` | a resolved comment thread: open / close; a text with folds: all of them |
| `d d` | remove the label under the cursor |
| `enter enter` | the agents update the branch · merge (when ready: auto-merge) · auto-merge off · status → close |
| `o` | open the stop on GitHub |
| `[` `]` · `<` `>` | the previous / next PR of the list · the previous / next view (typed as text in a filter or a comment) |
| `r` | read the PR again (the diff too) |
| `esc` | an edit: close (edited text: `esc` again within 2 s); back to the list (a thread narrower than 130 columns: the list in place of the PR) |
| `tab` / `shift+tab` | the next / previous region (the prompt; the sidebar: the list) |
| `ctrl+.` | the actions of the stop in focus (the diff: of its row) |
