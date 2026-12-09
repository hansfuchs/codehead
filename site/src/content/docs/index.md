---
title: Introduction
description: A terminal UI for coding agents. Write the task, follow the agents, read the risky part of the diff first.
---

<!-- DRAFT 2026-11-28: copy by an agent, the owner rewrites it before a deploy -->

codehead runs your coding agents (Claude Code, Codex, OpenCode and [10 more](/docs/requirements/#a-harness))
in your terminal, runs your tests, linters and benchmarks against what they wrote, and sorts the
diff so you read the risky part first. 1 task, its agents and everything they do: a **thread**.

<figure class="shot">
<img src="/demo/core.png" width="1920" height="1080" alt="The codehead thread view: the threads list, the agent EVA working, the chat with a change and a check, the prompt">
</figure>

<div class="hub">
<section>
<h2 class="label">Start here</h2>
<a class="frame" data-dither href="/docs/requirements/"><b>Requirements</b><span>a terminal, git, 1 harness</span></a>
<a class="frame" data-dither href="/docs/installation/"><b>Install</b><span>1 script, updates, uninstall</span></a>
<a class="frame" data-dither href="/docs/quick-start/"><b>Your first thread</b><span>task, agent, prompt, review</span></a>
<a class="frame" data-dither href="/docs/concepts/threads/"><b>Threads</b><span>the host, records, worktrees</span></a>
</section>
<section>
<h2 class="label">Work with agents</h2>
<a class="frame" data-dither href="/docs/concepts/agents/"><b>Agents</b><span>models, modes, sandbox, colors</span></a>
<a class="frame" data-dither href="/docs/concepts/messaging/"><b>Agents together</b><span>messages, replace, handoff</span></a>
<a class="frame" data-dither href="/docs/concepts/flows/"><b>Flows</b><span>steps, gates, loops</span></a>
<a class="frame" data-dither href="/docs/concepts/thread-view/"><b>Thread view</b><span>stream, questions, steering</span></a>
</section>
<section>
<h2 class="label">Review and ship</h2>
<a class="frame" data-dither href="/docs/concepts/review/"><b>Review</b><span>risk order, comments, staging</span></a>
<a class="frame" data-dither href="/docs/concepts/review/#the-evidence-ledger"><b>Checks</b><span>tests, lint, benches per turn</span></a>
<a class="frame" data-dither href="/docs/concepts/review/#ship"><b>Ship</b><span>push, pull request, merge</span></a>
<a class="frame" data-dither href="/docs/concepts/merge/"><b>Merge</b><span>pull requests, labels, checks</span></a>
</section>
<section>
<h2 class="label">Reference</h2>
<a class="frame" data-dither href="/docs/reference/keys/"><b>Keys</b><span>every key of each screen</span></a>
<a class="frame" data-dither href="/docs/reference/cli/"><b>CLI</b><span>commands and options</span></a>
<a class="frame" data-dither href="/docs/reference/configuration/"><b>Configuration</b><span>settings, colors, aliases</span></a>
<a class="frame" data-dither href="/docs/faq/"><b>Questions</b><span>privacy, subscriptions, Windows</span></a>
</section>
</div>

## How it fits together

| Part | What it does |
| --- | --- |
| `codehead` | the screens: task form, threads, agents, settings, thread view |
| thread host | `codehead host <id>`: 1 detached process per thread, runs its agents |
| agent session | 1 per agent: `claude -p` (stream-json), `codex app-server` for Codex, else the harness's ACP mode |
| codehead MCP server | the `send`, `agents` and `thread` tools every agent gets, more groups when the thread uses them |
| records | `thread.json` + `events.jsonl` per thread, 1 TOML file per agent |

The host keeps running when you close codehead. Its agents finish their turns, and the next
codehead you open shows everything that happened. See [threads](/docs/concepts/threads/).
