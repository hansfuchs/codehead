---
title: Questions
description: What the install script changes, what codehead sends, who maintains it.
---

<!-- DRAFT 2026-11-28: copy by an agent, the owner rewrites it before a deploy -->

## What does the install script change on my machine?

It downloads the release build for your OS and CPU from GitHub, compares its sha256, checks the
build attestation when `gh` is logged in, and puts 1 file, `codehead`, into `~/.local/bin`. Then
it prints which tools it found (`codehead tools`). It installs nothing else, never runs sudo and
never changes the OS trust store. `--with-extras` also installs the optional tools that need 0
root and prints each command first. `portless trust` (a local CA) runs only after your yes in
`codehead setup`, or with `codehead tools trust`. See
[installation](/docs/installation/).

## Does codehead send anything anywhere?

No telemetry, in the tool or on the site, and no analytics script. The site's host keeps
standard request logs. The tool makes at most 1 request per day to github.com to look for a newer
release; `CODEHEAD_NO_UPDATE_CHECK=1` turns that off. Your agents talk to their own providers,
as they do without codehead. `git` and `gh` talk to your remote when you push, open a pull
request or watch CI. Side jobs (classifier, reviewer, commit drafts) run on your 1st installed
harness or on a model server you configure, for example Ollama.

## What does it add over Claude Code in tmux?

Claude Code, Codex and the others stay the agents; codehead runs them. A multiplexer shows you
several at once. codehead also runs your checks after each turn
that changed files, runs your benchmarks when a change touches their `paths` and before ship, keeps the results per thread, sorts the diff for reading, tracks what you
read, and asks before a push when something is open. It runs the agents in a sandbox and keeps
each thread as plain files on disk. See [review](/docs/dx/review/).

## Is it OK to run my Claude or Codex subscription this way?

codehead starts the CLI you installed and logged in to: `claude -p` for Claude Code,
`codex app-server` for Codex, the Agent Client Protocol for the others. Your login stays inside that CLI. codehead has no API key of
its own and no token proxy. Whether your plan covers this kind of use is a question for your
provider's terms.

A work plan and a personal plan side by side: each goes into its
[space](/docs/concepts/spaces/), and a thread runs on the subscription of its space only.

## Was codehead written by agents?

Yes. Agents wrote it, most of it inside codehead itself. The maintainer wrote 0 lines of its Rust and has
read a few percent of it line by line. What holds the standard instead: clippy with warnings
as errors and 0 `#[allow]`, a rule suite (`tests/tidy`: file and function size, imports between
layers, naming), the tests on Linux and macOS in CI (on Linux, CI also fails when a sandbox test is skipped), and a perf
suite with a 20 ms budget per case (`just perf`). No outside Rust developer has reviewed the
sandbox yet.

## Windows? WSL?

Release builds exist for Linux and macOS, x86_64 and arm64. codehead is developed on Linux; on
macOS the test suite runs in CI. There is no Windows build, and WSL has not been tested.

## Who maintains it, and what if they stop?

Hans Fuchs, alone. codehead is Apache-2.0, has no server and no account, and stores threads as
`thread.json` and `events.jsonl` in a folder per thread. If the project stops, the binary you
have keeps working and the source stays forkable.

## Which harnesses are tested?

Claude Code is the harness codehead is built with every day. The other harnesses in the
[list](/docs/requirements/#a-harness) are wired (Codex over `codex app-server`, the rest over the
Agent Client Protocol) and have not been tested end to end yet (state of 2026-11-28).

## I already use an IDE. Is this for me?

Yes: codehead sits next to it. From a thread, it opens the thread's worktree in your IDE, or a
file of the diff at the line under the cursor: VS Code, Cursor, Windsurf, Zed, JetBrains or
`$EDITOR` in the terminal. You read and decide in codehead, and you edit by hand where you always
do.

## How do threads running in parallel stay out of each other's way?

A thread can get its own branch in its own git worktree, so 2 agents never write to the same
files. Each agent runs in a sandbox that limits what it can write and reach (see
[requirements](/docs/requirements/#sandbox)). Changes can still conflict when they merge: the
merge view names the conflict, and the agents can resolve it on the branch.

## Is it free?

Yes. codehead is Apache-2.0, with no paid tier, no account and no server. You pay your agent
provider, as you do without codehead.
