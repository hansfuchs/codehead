---
title: Shortcuts
description: "#name in a prompt: a text you wrote once, sent in full."
---

A shortcut is a name for a text you send often. Type `#review` in any prompt and it stands for
the text behind it:

```text
get the full diff of this thread reviewed by another agent and address every finding
- bring in another agent whose harness or model differs from yours (`agents`, then `send`); 0 other agent: review the diff yourself
- it writes 1 comment per finding, with severity
- address every finding: fix it, or answer why not
- ask for the next round until it reports 0 findings of medium or higher
- 3 rounds and still findings: go on, list the open ones
- finally, report back
```

## Built in

A new install has 7 shortcuts. Each is 1 goal with an exit rule and a limit that ends as blocked.

| Shortcut | Goal |
| --- | --- |
| `#address-pr-review` | wait until CI and every reviewer settle on the PR head, address every finding |
| `#green-ci` | make the CI of the PR head pass |
| `#perf` | make the change faster, proven by numbers |
| `#repro-fix` | fix the bug at its root cause, proven by a test |
| `#review` | get the full diff of this thread reviewed by another agent and address every finding |
| `#security` | check the code this thread touches for security faults and fix them |
| `#sync-docs` | make the docs true again for this diff |

## In the prompt

- `#` opens a dropdown of your shortcuts, filtered as you type the name. A 2nd box beside it
  shows the text of the shortcut under the cursor.
- `↑` `↓` put `#name` into the prompt at once: a live preview.
- `tab` / `enter` put the text in place of `#name`.
- A `#name` left in the prompt expands when you send. The agents get the text, your prompt
  history keeps the short name.
- The mouse over a `#name` (or the cursor in it) shows its text in a popup.

Shortcuts mix with everything else in a prompt: `@HAL #review` sends the review text to HAL,
`>sub #review` starts a [sub-thread](/docs/concepts/threads/#sub-threads) with it.

## Edit them

**settings** → **shortcuts**: the list left, the text right.

| Key | Action |
| --- | --- |
| `↑` `↓`, `j` `k` | pick a shortcut |
| `n`, `enter` on **+ add** | a new shortcut |
| `enter`, `→` | edit the text |
| `R` | rename |
| `d d` | delete |
| `ctrl+s`, `ctrl+enter` | save, back to the list |
| `esc` | back; edited text: `esc` again within 2 s drops the edits |

A name takes letters, digits, `_` and `-`.

## The file

Your own shortcuts live in `~/.config/codehead/shortcuts.toml` (with a home repo:
`<home>/codehead/shortcuts.toml`), 1 key per shortcut. The built-in shortcuts are not in the
file: a key with the name of a built-in replaces its text, an empty text hides it. A built-in
you left alone gets its newer text with each codehead update. codehead reads the file again
when it changes, so an edit in your editor applies at once.

```toml
tests = '''
run the tests. fix what fails. report the counts.
'''
review = '''
review the diff of this thread yourself. list each finding with file:line.
'''
perf = ''
```

## Recipes

- [Fix a bug with a test that proves it](/docs/recipes/fix-a-bug/)
- [Clear PR feedback from the terminal](/docs/recipes/pr-feedback/)
