---
title: Questions
description: What the install script changes, what codehead sends, who maintains it.
---

## Start

### Is it free?

Yes. codehead is Apache-2.0, with no paid tier, no account and no server. You pay your agent
provider, as you do without codehead.

### Windows? WSL?

Release builds exist for Linux and macOS, x86_64 and arm64. codehead is developed on Linux; on
macOS the test suite runs in CI. There is no Windows build, and WSL has not been tested.

### Which harnesses are tested?

Claude Code is the harness codehead is built with every day. The other harnesses in the
[list](/docs/requirements/#a-harness) are wired (Codex over `codex app-server`, the rest over the
Agent Client Protocol) and have not been tested end to end yet. What each one
supports: [the table](/docs/concepts/agents/#what-each-harness-supports).

### Do I need a git repository?

For branches, worktrees, the diff and the checks: yes. The chat with agents
also works in a folder without git.

### I already use an IDE. Is this for me?

Yes. `e` on a line of the diff opens it in the [code tab](/docs/dx/code-tab/), in Helix or Neovim.
If you prefer VS Code, Cursor, Windsurf, Zed or JetBrains, turn the code tab off and `e` opens the
line there: [use it with your IDE](/docs/guides/ide/). Either way, the agent hears what you changed
before its next turn.

## Privacy and your machine

### What does the install script change on my machine?

It downloads the release build for your OS and CPU from GitHub, compares its sha256, checks the
build attestation when `gh` is logged in, and puts 1 file, `codehead`, into `~/.local/bin`. Then
it prints which tools it found (`codehead tools`). It installs nothing else, never runs sudo and
never changes the OS trust store. `--with-extras` also installs the optional tools that need 0
root and prints each command first. `portless trust` (a local CA) runs only after your yes in
`codehead setup`, or with `codehead tools trust`. See
[installation](/docs/installation/).

### Does codehead send anything anywhere?

No telemetry, in the tool or on the site, and no analytics script. The site's host keeps
standard request logs. The tool makes at most 1 request per day to github.com to look for a newer
release; `CODEHEAD_NO_UPDATE_CHECK=1` turns that off. Your agents talk to their own providers,
as they do without codehead. `git` and `gh` talk to your remote when you push, open a pull
request or watch CI. Side jobs (classifier, reviewer, commit drafts) run on the lead
agent's harness (else your 1st installed one) or on a model server you configure, for example Ollama.

### Is it OK to run my Claude or Codex subscription this way?

codehead starts the CLI you installed and logged in to: `claude -p` for Claude Code,
`codex app-server` for Codex, the Agent Client Protocol for the others. Your login stays inside that CLI.
codehead has no API key of its own and no token proxy. Whether your plan covers this kind of use is a question for your
provider's terms.

A work plan and a personal plan side by side: each goes into its
[space](/docs/concepts/spaces/), and a thread runs on the subscription of its space only.

### Where are my threads stored?

In `~/.local/share/codehead/threads/`, 1 folder per thread, as JSON. Delete a thread and its folder
goes. Each file: [files](/docs/reference/files/).

### Does codehead change my git config?

Your own (`~/.gitconfig`): never. In a repository, the 1st thread with a worktree sets 1 key,
`extensions.worktreeConfig = true`. That lets codehead give a worktree its own hooks folder: your hooks, plus
1 that keeps the worktree on its thread's branch. The main checkout keeps its hooks. An agent
can set its branch's and user keys in `.git/config`; every other key waits for your yes:
[sandbox](/docs/concepts/agents/#sandbox).

## Threads

### How do threads running in parallel stay out of each other's way?

A thread can get its own branch in its own git worktree, so 2 agents never write to the same
files. Each agent runs in a sandbox that limits what it can write and reach (see
[requirements](/docs/requirements/#sandbox)). Changes can still conflict when they merge: the
merge view names the conflict, and the agents can resolve it on the branch.

### Can 2 threads work on the same branch?

Yes, in the same folder, and then they write to the same files. Git allows a branch in 1 worktree
only. For 2 tasks at once, give each thread a new branch and worktree.

### Does it work with GitLab?

Partly. Issues work like GitHub's, and merge requests show in the list with `glab` logged in, but
`enter` opens them in the browser. The merge view is for GitHub pull requests. See
[issue trackers](/docs/guides/issue-trackers/) and [merge](/docs/dx/merge/).

## Other tools

### What does it add over Claude Code in tmux?

Claude Code, Codex and the others stay the agents; codehead runs them. A multiplexer shows you
several at once. codehead also runs your checks after each turn that changed files, runs your
benchmarks when a change touches their `paths` and before ship, keeps the results per thread,
sorts the diff for reading, tracks what you read, and asks before a push when something is open. It runs the agents in a sandbox and keeps
each thread as plain files on disk. See [review](/docs/dx/review/). What each pane becomes:
[from Claude Code in tmux](/docs/guides/from-claude-code-in-tmux/). Its terminals belong to a
checkout and end when you quit codehead. Keep tmux for anything that must outlive it.

### How is this different from worktrees in VS Code?

VS Code can open and compare worktrees too. In codehead a worktree belongs to a thread, together
with its agents, its diff, its check results, its editor and its terminals. Switch threads and all
of them switch with it.

### Does it use my Helix, Neovim, shell and yazi config?

Helix, Neovim and your shell: yes. Helix starts on a copy of your config, with a few keys added for
codehead and its colors unless you set a theme. yazi: no, it runs with codehead's own config, so
your plugins and keymap don't load there.

### I use Conductor, Orca or Paradev. What moves over?

Your branches, worktrees and setup scripts. Chats stay in the old app. A guide per tool:
[Conductor](/docs/guides/from-conductor/), [Orca and Paradev](/docs/guides/from-desktop-apps/),
[herdr](/docs/guides/from-herdr/), [Claude Code in tmux](/docs/guides/from-claude-code-in-tmux/).

## The project

### Was codehead written by agents?

Yes. Agents wrote it, most of it inside codehead itself. The maintainer wrote 0 lines of its Rust and has
read a few percent of it line by line. What holds the standard instead: clippy with warnings
as errors and 0 `#[allow]`, a rule suite (`tests/tidy`: file and function size, imports between
layers, naming), the tests on Linux and macOS in CI (on Linux, CI also fails when a sandbox test is skipped), and a perf
suite with a 20 ms budget per case (`just perf`). No outside Rust developer has reviewed the
sandbox yet.

### Who maintains it, and what if they stop?

Hans Fuchs, alone. codehead is Apache-2.0, has no server and no account, and stores threads as
`thread.json` and `events.jsonl` in a folder per thread. If the project stops, the binary you
have keeps working and the source stays forkable.

## Getting help

Something does not work: [troubleshooting](/docs/troubleshooting/) has the symptoms and what to put
into an issue. Questions and ideas: [GitHub](https://github.com/hansfuchs/codehead/issues).
