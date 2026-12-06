---
title: Projects
description: Group threads by goal, give their agents a brief, let agents name the threads.
---

A **project** is a goal in a repo that takes more than 1 thread: `website refinement`,
`bug fixes`, 1 per feature. A thread belongs to 0, 1 or more projects of its repo. The thread
lists filter by project; the agents of a thread read the briefs of its projects.

## Briefs

1 project = 1 Markdown file, its **brief**: the goal, the decisions, the open points.

```markdown
---
title: Website refinement
---

Goal: the landing page says in 5 s what codehead does.

## Decisions

## Open
```

`done: true` in the front matter marks a project done: out of the pickers, its threads keep it.

Where the briefs live: the home repo, in the repo's dir there. That is the `Notes:` dir of the
repo's line in the home repo's `AGENTS.md`, else `<home repo>/<repo name>/`; the briefs go in
its `projects/`. 0 home repo: `~/.local/share/codehead/projects/<repo name>/`.

## The projects tab

Settings → projects, or `>projects` on the task screen. The repo row (`←` `→`), the projects of
that repo with their thread counts, the brief of the project under the cursor.

The task screen shows its project row only in a repo with 1+ open project, and never in a repo
with an issue tracker (`.codehead/tracker.toml`): the issue row takes its place. Agents get the
`projects` tool only in a repo with projects.

| Key | Action |
| --- | --- |
| `n` | new project: a title field, a brief field (`tab` switches); `ctrl+s` makes the file |
| `enter` / `e` | edit title and brief here (`ctrl+s` save, `esc` close) |
| `x` | done / active |
| `d d` | delete the brief |
| `o` | open the brief in the IDE (`editor` setting) |
| `r` | read the briefs again |

Only you make projects. An agent never does.

## Assign

- **new** tab: the **project** row below the repo row: `enter` opens a dropdown (type to filter, the brief of the project under the cursor beside it; `enter` pick, `tab` add 1 more).
  `auto` (the default): the agents pick.
- edit form of a thread (`e` on its row): the same picks; `auto` hands them back to the agents.
- the agents: once the work is clear, the `projects` tool puts the thread in the fitting projects.
  Your picks stay: an agent changes only `auto` threads.

## Filter

The thread lists (threads tab, `ctrl+p` → threads) have a **project** row below the **repo**
row: `all`, each project (most threads first), `0 projects`. The thread's row names its projects on a
line below its title.

The filter takes words too:

| Word | Threads |
| --- | --- |
| `project:web` | in a project whose slug starts with `web` |
| `kind:fix` | on a branch `fix/…` |
| `area:menu` | with a title `menu: …` |
| `chain:6b07e8b7` | of the [chain](/docs/concepts/threads/#chains) of that thread (any of its ids, a prefix too) |
| `repo:acme` | in a repo whose dir name starts with `acme` |
| `is:working` | whose state starts so: `working`, `blocked` (a question waits), `unread`, `draft`, `archived`, `shipped` |

The **status** row sorts the active threads: `open`, `stale`, `shipped`. codehead reads the status
from git and the agents' reports. Where it is wrong, set it by hand: `ctrl+.` on the thread →
`mark open` (stays open, 0 auto-archive), `mark shipped` (until its agents work again) or
`unmark` (the read status again). The threads tab also takes the keys `o`, `s`, `x`.

A thread on the default branch is `shipped` when its work is committed:

- its files are known (the edits record, else the edit tool calls in its log) and 0 of them is dirty
  after a commit that holds them, or
- codehead made a commit for it (changes view, ship): the commit id is in the thread's record.

A thread with 0 known files never ships on a commit of another thread. An agent turn after the
commit, with 0 `done` report since, opens the thread again. A thread whose work dir is not a repo
takes the repo of the files its agents edit.

## Names

The agents name the thread after its work with the `thread` tool (op title): after the 1st
turn, again when the work changes direction.

- title: `area: outcome`, e.g. `menu: live quick commands`. A vague title (`misc. improvements
  #8`) gets refused.
- branch (a thread in its own worktree): `<kind>/<area>-<slug>`, e.g. `feat/menu-live-commands`.
  Kinds: `feat` `fix` `refactor` `perf` `docs` `test` `chore` `style` `ci` `build`. codehead
  renames the branch, also a pushed one: on GitHub with the rename API (open pull requests
  follow), elsewhere the new name gets pushed and the old one stays on the remote.
- a title you wrote (new tab, edit form) stays: the agents still name the branch.
