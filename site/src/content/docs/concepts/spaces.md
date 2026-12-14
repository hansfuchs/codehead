---
title: Spaces
description: Work and personal side by side, each with its own folders, GitHub, subscriptions and tools.
---

<!-- DRAFT 2026-12-14: copy by an agent, the owner rewrites it before a deploy -->

A space keeps 2 sides of your work apart: its folders, its GitHub owners, its logins, its
tools. Each thread runs in 1 space. An agent on a thread of `work` reads 0 folder of
`personal`, pushes to 0 repo outside the work owners and runs on a work subscription; the other
way round the same.

codehead ships 2 spaces, `personal` (mauve) and `work` (sky): the first start writes their
files when the spaces dir is missing. Accounts you had before go in by name: `*@work` into
`work`, `*@personal` and `*@private` into `personal`; other accounts and the default logins stay
in 0 space until you add them. The setup wizard asks the same (`2 spaces: …` or
`skip: 0 spaces, every agent reaches every repo`). Delete both files and codehead runs as
before spaces: every agent reaches every repo, 1 login per harness.

**settings › spaces** (the 1st group of the settings rail) has 1 page per space and
`+ new space`.

## A thread's space

A thread gets its space at its start and keeps it; its sub-threads, forks and handoffs take
the same one.

1. **Folder.** The repo lies under a folder of a space (`roots`): that space. Under 2 folders,
   the longer one wins: `~/projects/acme/fork` in `personal` beats `~/projects/acme` in `work`.
2. **Origin owner.** Else the GitHub owner of its `origin` remote, when a space lists it in
   `github.owners`.
3. **Your pick.** Else the new tab's repo row says `in no space` and a row `space` shows:
   `▪ personal  ▪ work  + new space`, `←` `→` pick. It is preselected only when the origin
   owner is a space's `github.user`. The thread waits for a pick (`pick a space (←→)`). At the
   start the picked space takes the repo: its folder into `roots`, its origin owner into
   `github.owners` when 0 space lists it yet. So you answer once per repo. `+ new space` opens
   the new space form; save or cancel goes back to the task.

A thread from before spaces has 0 space: it runs as before (its agent's account or the
default login, nothing hidden) and sees every thread.

## Agents

An agent file's `space` key, the **space** row of the agent form:

| `space` | Form | Runs |
| --- | --- | --- |
| `"work"` | `work only` | on threads of `work` only, on a subscription of `work`. Its card shows `▪` in the space's color |
| unset | `any space` | on any thread, on the subscription of the thread's space |

An agent of 1 space never joins, replaces (`⇄`), takes a flow step or gets a `send` on a thread
of another space: `@ada works in space work only: 0 agent of another space on this thread`.
An agent from before spaces with `account = "work"` and 0 `space` works in the space that holds
`<harness>@work`.

With spaces the agent form's harness list has 0 `@account` rows: the subscription follows the
space. A row **subscription** shows only when the agent's space holds 2+ subscriptions of its
harness. The profile sidebar shows the agent's `space`, `runs on` per space (yellow:
`work · 0 claude subscription`) and `reaches`.

## Subscriptions

A subscription is a login of a harness, named by its key: `claude@work` is the claude
[account](/docs/concepts/agents/#subscription-accounts) `work`; a bare `claude` or `codex` is
the harness's default login (`~/.claude`, `~/.codex`). A key belongs to 1 space at most. The 1st
key of a harness in a space is the one its agents run on, unless the agent's own `account` is
in the space.

On a space's page, the row **subscriptions** lists them: key, login e-mail, plan, state
(`signed in`, `renew soon`, `expired`, `0 login`, `default login`), the 5 h and 7 d usage; `-`
where 0 file says. `+ Claude Code` and `+ Codex` sign a new one in: the TUI hands the terminal
to the browser sign-in (`codehead account add`), the account is named after the space (`work`,
`work-2` when taken). A login another space holds already is dropped:
`✕ me@example.com is in personal already · sign-in dropped`. `r` on a subscription renews its
sign-in, `d d` takes it out of the space (the account stays signed in).

A turn, a side job or a window warm-up of a thread in a space runs on that space's subscription
only, never on the default login in place of a missing one. 0 subscription of the agent's
harness in the space: the spawn is refused and the chat asks
`0 claude subscription in space work: add 1, then send again`, with 1 option per subscription
of this machine that 0 space holds and `+ sign in`. A side job without a setting runs on the
thread's lead agent, else the 1st installed harness with a subscription in the space.

## What other spaces cannot reach

The host enforces each of these; the TUI shows them as `hidden`.

- **Folders and worktrees.** The sandbox hides the folders of every other space and the
  checkouts of their threads, in every [access template](/docs/concepts/agents/#sandbox),
  `open` too. A folder of your space inside another space's folder stays in reach (the longer
  folder wins). An old access grant into another space's folder is dropped at the host's start,
  with 1 note on the thread: `access dropped: <path> write. A thread of a space never reaches
  another space's folders`.
- **codehead's data.** The data dir is hidden, but for the records of the threads of the same
  space (the thread's dir, its host log, its pasted files) and what every sandbox reads
  (codehead's builds, the git and gh shims, the model list, the usage limits). Unsent drafts
  are hidden.
- **Harness state.** Claude Code of a space runs with its own `CLAUDE_CONFIG_DIR`,
  `<data>/spaces/<id>/claude`: transcripts, memory, history, `.claude.json`, todos, MCP
  servers and plugins of that space only. `skills` and `CLAUDE.md` are linked from `~/.claude`;
  `settings.json` is copied at each start with 6 keys only (`permissions`, `model`,
  `effortLevel`, `outputStyle`, `alwaysThinkingEnabled`, `includeCoAuthoredBy`): never `env`,
  `mcpServers`, `hooks`, `statusLine`, `enabledPlugins` or a helper that prints a token. At
  the host's start, the transcripts and memory of the space's folders move from
  `~/.claude/projects` into it. A space that holds the default login `claude` uses `~/.claude`.
  A codex account is its own `CODEX_HOME` already; its `config.toml` drops the MCP servers
  another space lists. The other spaces' state dirs are hidden.
- **Scratchpads.** Claude Code's scratchpads (`/tmp/claude-<uid>/<folder>`) of other spaces'
  folders are hidden.
- **Threads and agents.** codehead's tools for agents (`agents`, `send`, `thread_read`,
  `thread_create`, `repo_map`, `workers`, `stash`, `review`, `flow`), the `@` mention picker,
  handoffs and linked repos reach the same space only. A thread of 0 space reaches all.
- **Secrets.** As in every sandbox: `~/.ssh`, `~/.aws`, `~/.config/gh` and the other key
  folders stay hidden.

### GitHub

The host runs `git push`, `fetch`, `pull`, `ls-remote`, `clone` and the allowed `gh` calls for
the sandbox (see [Agents → Sandbox](/docs/concepts/agents/#sandbox)). On a thread of a space
they reach only repos of the space's `github.owners`; everything else stays refused as before.

- The check reads the URL git really uses: `pushurl`, `insteadOf`, `pushInsteadOf`, an ssh host
  alias (`git@github-work:acme/app`, resolved with `ssh -G`). An alias ssh does not know is
  refused.
- `gh -R` / `--repo` and `gh api repos/<owner>/…`, `orgs/<owner>/…` are checked the same way.
- A refusal names the rule, never a path: `push refused: acme is not a GitHub owner of space
  personal`.
- **gh login.** With `github.user` set, gh and git over HTTPS run with that user's token
  (`gh auth token --user`), and 0 other credential helper. 0 token for that user: gh is
  refused (`gh auth login`), never run as your default login.
- **ssh key.** With `github.ssh_key` set, git over ssh uses that key alone
  (`ssh -i <key> -o IdentitiesOnly=yes`), and the sandbox's ssh agent lists and signs with
  that key only. 0 key: the agent lists 0 key and only the owner check holds (the page:
  `ssh key  none · owner check only`).
- **git identity.** `git.email` is `user.email` of the space's commits, in the sandbox and on
  the host.

### Tools

`mcp` lists the codehead MCP servers (names in `mcp.toml`), trackers and endpoints of a space.
A tool 1 or more spaces list reaches only their threads; a tool 0 space lists reaches every
thread. A side job set to an endpoint or an agent of another space is refused. Claude's own MCP
servers live in the space's state dir (above).

### Sandbox off

With 2+ spaces, an agent that runs 0 sandbox (setting `sandbox = "off"`, or `sandbox = "off"`
in its file) sees every space. On a thread of a space it starts only once you let it out for
that thread: `>sandbox`, its row `0 sandbox · other spaces visible: enter confirms`. Its card
then says `⚠ sandbox off · other spaces visible`. The space page's row **sandbox** reads
`on · other spaces hidden` or `off · every repo in reach`; the thread's access panel
`other spaces  hidden · …` or `visible: sandbox off`.

## In the TUI

- **Filter row `space`** on the threads, agents and merge tabs, in `ctrl+p` and the thread
  sidebar: `space   all 7  ▪ work 4  ▪ personal 3`. `←` `→` pick; 1 pick per session, the same
  on every tab. The agents tab adds `any space` (agents of 0 space). A pull request belongs to the
  space that lists its GitHub owner. Switching is a filter, never a mode: both spaces run side by
  side.
- **Marks.** A thread or pull request card: `▌` in the space's color in its 1st column. The thread
  view's header: `▪ work` before the title.
- **settings › spaces.** Rows: name, color, folders, github user, github owners, ssh key, git
  identity, subscriptions, agents (the names of `work`, then `+3 of any space`), home repo, mcp
  servers, sandbox. Each edit saves the file. The new space form has the same rows and a
  preview (`hides from`, `runs on`); cancel drops the accounts its sign-ins made and writes 0
  file. `d d` on a rail entry deletes the space, refused while threads use it:
  `✕ work has 4 threads` and their titles. Keys: [keys](/docs/reference/keys/#spaces).

## The space file

1 file per space: `~/.config/codehead/spaces/<id>.toml`. The id is the file name (a-z, 0-9,
`-`) and never changes: a thread stores it. A rename edits `name`. The files are read only in
every sandbox.

```toml
# ~/.config/codehead/spaces/work.toml
name = "work"
color = "sky"                                  # sky · mauve · teal · peach
roots = ["~/projects/acme"]                    # folders: a repo under 1 is in the space
github = { user = "me-acme", owners = ["acme", "github.acme.com/platform"], ssh_key = "~/.ssh/id_acme" }
git = { email = "me@example.com" }             # user.email of its commits
subscriptions = ["claude@work", "codex@work"]  # key per login; the 1st of a harness runs its agents
home = "~/projects/acme/handbook"              # its threads' home repo; unset: the setting home
mcp = ["acme-tools"]                           # codehead MCP servers, trackers, endpoints of this space
```

| Key | Meaning |
| --- | --- |
| `name` | the name the TUI shows; unset: the id |
| `color` | `sky`, `mauve`, `teal` or `peach` (red, yellow and green are states); unset: `sky` |
| `roots` | folders; `~` expands |
| `github.user` | the gh login of its gh and HTTPS calls; unset: your default login |
| `github.owners` | `owner` on github.com, `host/owner` elsewhere |
| `github.ssh_key` | the private key of its ssh pushes (its `.pub` next to it); unset: owner check only |
| `git.email` | the git identity of its commits; unset: git's own |
| `subscriptions` | keys: `claude@<account>`, `codex@<account>`, or `claude` / `codex` for the default login |
| `home` | home repo of its threads (`$CODEHEAD_HOME_REPO`); a dir that is missing: none, never another space's |
| `mcp` | the tools of this space, see [Tools](#tools) |

A folder, a GitHub owner or a subscription in 2 spaces is an error: the spaces do not load and
`codehead space` names both.

## CLI

```text
codehead space [list | add <id> [sky|mauve|teal|peach] | folder <id> <path>]
```

`list` (also with 0 words): 1 line per space with its folders, owners and subscriptions. `add`:
a new file with its name and color (default `sky`). `folder`: an existing folder into the
space's `roots`. See [CLI](/docs/reference/cli/).

## Limits

- Paths outside every folder follow the access template: under `read`, `~/Downloads` and
  `~/Documents` stay readable from both spaces.
- The network is not per space.
- A folder reached through a symlink does not match its space: give the real path.
- The notes dir and path aliases are 1 set for all spaces; a note inside a space's folder is
  hidden from the others.
