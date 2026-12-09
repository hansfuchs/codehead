---
title: Quick start
description: From 0 to a running thread in a few minutes.
---

<!-- DRAFT 2026-11-28: copy by an agent, the owner rewrites it before a deploy -->

1. Install codehead:

   ```sh
   curl -fsSL https://codehead.sh/install | sh
   ```

2. Start it in a git repository:

   ```sh
   cd ~/projects/my-app
   codehead
   ```

3. Make your first agent. The wizard does it with you (`codehead setup`: harnesses, home repo,
   crew, a tutorial with scripted agents). By hand, on the **agents** tab: a name, the harness `claude` (or
   `claude/opus`), a mode. `autopilot` works without asking; `supervised` asks before each
   tool call. The agent is a file now: `~/.config/codehead/agents/<name>.toml`.

4. Back on the **new** tab (`F1`; `F1`-`F5` or `alt+1`-`alt+5` switch tabs), type the task in the prompt: its 1st
   line is the thread's title (or type one in the title field). `@` lists agents, `>`
   lists commands, `tab` moves between fields.

5. Pick where the work runs in the **where** row (`←` `→`): the current branch, another
   branch, a new branch, or a new branch with its own worktree.

6. Start the thread. The thread view opens: the agents on top, the stream in the middle, your
   prompt below. Send more with `ctrl+enter`.

7. Review the work in the changes view (`F2` or `alt+2`): files sorted by what to read first, comments on
   lines, a file marked read with `v`. See [review](/docs/concepts/review/).

`esc esc` goes back to the start screen. The thread keeps running: open it again from the
**threads** tab, or with `codehead --view <thread>`. Plain `codehead` opens the thread updated last.
