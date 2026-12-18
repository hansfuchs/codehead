---
title: Quick start
description: From 0 to a reviewed change in 7 steps.
---

You need a git repository with tests, and 1 [harness](/docs/requirements/#a-harness) installed and
logged in, for example Claude Code or Codex.

## 1. Install

```sh
curl -fsSL https://codehead.sh/install | sh
```

## 2. Start it in a git repository

```sh
cd ~/projects/my-app
codehead
```

## 3. Make your first agent

The wizard does it with you: your harnesses, a crew of agents, a tutorial with scripted agents.

```sh
codehead setup
```

<figure class="shot">
<a href="/shots/setup-crew.webp"><img src="/shots/setup-crew.webp" width="962" height="638" decoding="async" alt="The setup wizard on its crew step: solo, pair or crew, here NOVA as the builder and VOLT as the reviewer"></a>
</figure>

By hand: settings (`F4`) → **agents** → a name, the harness (`claude`, or `claude/opus` for a fixed
model) and a mode. `autopilot` works without asking, `supervised` asks before each tool call.
The agent is a file now: `~/.config/codehead/agents/<name>.toml`.

## 4. Write the task

Open the **new** tab (`F2`) and type what you want. A first task for any repository with tests:

```text
Find a small bug in this repo and fix it. Add a test that fails without the fix.
```

<figure class="shot">
<a href="/shots/qs-task.webp"><img src="/shots/qs-task.webp" width="1280" height="800" loading="lazy" decoding="async" alt="The new tab: the task in the prompt, below it the repo, the space and the branch, then a card per agent with EVA picked"></a>
</figure>

Below the prompt: your agents, and what the start still needs. `ctrl+enter` goes to the next
open line (`○`), and starts the thread once there is none.

- **agents**: `space` on a card picks the agent, letters filter the cards. The next thread in this
  repository has the same agents picked.
- **space**: asked once per repository. `←` `→` pick `personal`, `work` or a new one, `space`
  takes it. A [space](/docs/concepts/spaces/) keeps work and private repositories apart.

## 5. Pick where it runs

**↓ more options** (or `↓` past the last line) shows every field. `enter` on the **branch** row lists the places: the current branch (default), another branch, a
new branch, or a new branch with its own worktree.

<figure class="shot crop">
<a href="/shots/qs-where.webp"><img src="/shots/qs-where.webp" width="1280" height="290" loading="lazy" decoding="async" alt="The open list of the branch row: existing branches, a new branch with a worktree, a new branch, the current branch"></a>
</figure>

Pick **+ new branch + worktree** to keep your checkout as it is. The agent then works in its own
folder, and a 2nd thread can run next to it.

## 6. Start

`ctrl+enter` starts the thread. Its view opens: what the agent does, your prompt below.

<figure class="shot">
<a href="/shots/qs-thread.webp"><img src="/shots/qs-thread.webp" width="1280" height="800" loading="lazy" decoding="async" alt="A thread: a test fails, the agent EVA changes 1 line in retry.rs, the test passes, then its summary"></a>
</figure>

- You see an editor instead? A terminal editor is installed, so the thread opens on its code
  tab. `alt+2` shows the chat.
- Send more at any time with `ctrl+enter`. An agent with a question waits for your answer below
  the chat.
- `esc esc` goes back to the start screen and the thread keeps running. Open it again from the
  threads sidebar (`alt+t`).

## 7. Review the work

`F3` opens the changes view: the diff, the files to read first on top.

<figure class="shot">
<a href="/shots/docs-review.webp"><img src="/shots/docs-review.webp" width="1139" height="931" loading="lazy" decoding="async" alt="The changes view: files by risk on the left, the diff with a comment on 2 lines on the right"></a>
</figure>

- `v` marks a file as read.
- `c` on a line writes a comment, `ctrl+enter` sends your comments to the agent.
- `ctrl+.` in the panel → **ship** commits, pushes or opens the pull request.

codehead also runs your tests and linters itself, once the agent has named their commands. See
[the evidence ledger](/docs/dx/review/#the-evidence-ledger).

## You know the loop

Task, agent, review. Next:

- [Get a second opinion before you merge](/docs/recipes/second-opinion/): another model reviews the diff
- [Take an issue to a merged pull request](/docs/recipes/issue-to-merge/): from the tracker to `main`
- [Fix a bug with a test that proves it](/docs/recipes/fix-a-bug/): the test fails first
- [Thread view](/docs/concepts/thread-view/) and [keys](/docs/reference/keys/): what each part does
- Something does not work: [troubleshooting](/docs/troubleshooting/)

You already run agents another way? See what moves over from
[Claude Code in tmux](/docs/guides/from-claude-code-in-tmux/),
[Conductor](/docs/guides/from-conductor/), [herdr](/docs/guides/from-herdr/) or a
[worktree desktop app](/docs/guides/from-desktop-apps/).
