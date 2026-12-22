---
title: Introduction
description: Your editor and your coding agents, in 1 terminal. Write and hand off parts, or delegate whole tasks and read the risky part first.
---

codehead is the terminal workspace for coding with agents or handing them whole
tasks, so you move at their speed and still know your codebase.

It runs your coding agents (Claude Code, Codex, OpenCode and [16 more](/docs/requirements/#a-harness))
in your terminal, runs your tests, linters and benchmarks against what they wrote, and sorts the
diff so you read the risky part first. 1 task, its agents and everything they do: a **thread**.

<figure class="shot">
<a href="/shots/docs-crew.webp"><img src="/shots/docs-crew.webp" width="1920" height="1080" decoding="async" alt="A thread: HAL checks the commit EVA sent it, approves and reports done"></a>
</figure>

<div class="hub">
<section>
<h2 class="label">Start here</h2>
<a class="frame" data-dither href="/docs/quick-start/"><b>Quick start</b><span>from 0 to a reviewed change</span></a>
<a class="frame" data-dither href="/docs/requirements/"><b>Requirements</b><span>a terminal, git, 1 harness</span></a>
<a class="frame" data-dither href="/docs/installation/"><b>Install</b><span>1 script, updates, uninstall</span></a>
<a class="frame" data-dither href="/docs/faq/"><b>Questions</b><span>privacy, subscriptions, Windows</span></a>
</section>
<section>
<h2 class="label">Get something done</h2>
<a class="frame" data-dither href="/docs/recipes/fix-a-bug/"><b>Fix a bug</b><span>with a test that proves it</span></a>
<a class="frame" data-dither href="/docs/recipes/issue-to-merge/"><b>Issue to merge</b><span>from the tracker to main</span></a>
<a class="frame" data-dither href="/docs/recipes/second-opinion/"><b>Second opinion</b><span>another model reviews the diff</span></a>
<a class="frame" data-dither href="/docs/recipes/"><b>All 12 recipes</b><span>each with a prompt to copy</span></a>
</section>
<section>
<h2 class="label">Coming from</h2>
<a class="frame" data-dither href="/docs/guides/from-claude-code-in-tmux/"><b>Claude Code in tmux</b><span>what your panes become</span></a>
<a class="frame" data-dither href="/docs/guides/from-conductor/"><b>Conductor</b><span>scripts, worktrees, the day</span></a>
<a class="frame" data-dither href="/docs/guides/from-herdr/"><b>herdr</b><span>what it keeps doing better</span></a>
<a class="frame" data-dither href="/docs/guides/from-desktop-apps/"><b>Desktop apps</b><span>Paradev, Orca</span></a>
</section>
<section>
<h2 class="label">Look it up</h2>
<a class="frame" data-dither href="/docs/reference/keys/"><b>Keys</b><span>every key of each screen</span></a>
<a class="frame" data-dither href="/docs/reference/cli/"><b>CLI</b><span>commands and options</span></a>
<a class="frame" data-dither href="/docs/reference/configuration/"><b>Configuration</b><span>settings, colors, aliases</span></a>
<a class="frame" data-dither href="/docs/troubleshooting/"><b>Troubleshooting</b><span>what you see, why, the fix</span></a>
</section>
</div>

## Who it is for

You run coding agents every day, more than 1 at a time, and you read what they write before it
merges. You like a terminal. If you run 1 agent now and then, its own CLI is enough.

## How a task runs

1. You write a **[task](/docs/concepts/tasks/)** and start it. It is a
   **[thread](/docs/concepts/threads/)** now, on its own branch when you want.
2. 1 or more **[agents](/docs/concepts/agents/)** work on it in a sandbox. They can talk to
   [each other](/docs/concepts/messaging/) and follow the steps of a [sequence](/docs/dx/sequences/).
3. After each turn that changed files, codehead runs your
   **[checks](/docs/dx/review/#the-evidence-ledger)** and keeps the results.
4. You **[review](/docs/dx/review/)** the diff, the risky files first. Comment on a line, or
   press `e` and edit it in the **[code tab](/docs/dx/code-tab/)**. The agents get both.
5. You ship: commit, push, pull request, **[merge](/docs/dx/merge/)**.

## How it fits together

| Part | What it does |
| --- | --- |
| `codehead` | the screens: code, new thread, merge, settings, thread view; the threads on `alt+t` |
| thread host | `codehead host <id>`: 1 detached process per thread, runs its agents |
| agent session | 1 per agent: `claude -p` (stream-json), `codex app-server` for Codex, else the harness's ACP mode |
| codehead MCP server | [10 tools](/docs/concepts/messaging/) for every agent: messages, status, review comments, sequence steps, drafts |
| records | `thread.json` + `events.jsonl` per thread, 1 TOML file per agent |

The host keeps running when you close codehead. Its agents finish their turns, and the next
codehead you open shows everything that happened. See [threads](/docs/concepts/threads/).
