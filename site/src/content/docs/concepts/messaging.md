---
title: Agents together
description: How agents message each other, bring each other in and report.
---

Every agent session gets codehead's MCP server (`codehead mcp`). Every session gets the same
tools: a changed tool list would re-write the harness's prompt cache.

| Tool | Input | Effect |
| --- | --- | --- |
| `send` | `to` (name or names), `message` | a message to other agents on the thread |
| `agents` |  | every agent: harness, model, mode, on the thread or not |
| `thread` | `op` `status` (`state`: `blocked`, `review`, `done`; `note?`), `title` (`title`, `branch?`), `checks`, `bench` | a status row in the thread; the thread's title and branch; the repo's confirmed [checks and benches](/docs/dx/review/#the-evidence-ledger) |
| `thread_create` | `message`, `title?`, `agents?`, `where?` (`worktree`, `current`) | a new thread as a [draft](/docs/concepts/tasks/#drafts): 0 threads start, you start it from the new tab |
| `thread_read` | `question`, `id?`, `search?` | the side model answers from the logs of the thread's [chain](/docs/concepts/threads/#chains) (`id`: another thread, only when you name it) |
| `review` | `op` `comment`, `list`, `resolve`, `reply` | review comments on the changes |
| `sequence` (alias `flow`) | `op` `step`, `suggest` | the agent's [sequence](/docs/dx/sequences/) |
| `stash` | `op` `name`, `restored`; `id` | entries of your stash |
| `workers` | `briefs` (1 to 6) | read-only research on a cheap model, each answer with its quote |
| `file_done` | `file` | the agent is done with a file it edited: its lock in the [code tab](/docs/dx/code-tab/) opens |
| `repo_map` | `budget?` | 1 line per tracked file with its top-level symbols |

The system prompt holds only what stays fixed for a session. The thread's title and its agents
go at the end of the next message when they changed (`[codehead] Thread: …`), as
does the note of edits since the agent's last turn.

An agent sees only what is sent to it. A message reaches the other agent as a prompt that
starts with `[from @name]`; you see it in the stream as `name → other`. Sending to an agent
that is not on the thread brings it in.

A typical split:

```text
add retries to the webhook sender, then ask @bob for a review
```

The lead does the work and calls `send` with `to: "bob"`. bob joins, reviews, and answers
the lead with `send` in turn. You can step in at any time: a message with `@bob` goes to bob
only.

<figure class="shot">
<a href="/shots/docs-crew.webp"><img src="/shots/docs-crew.webp" width="1920" height="1080" loading="lazy" decoding="async" alt="HAL checks the commit EVA sent it, approves and reports done"></a>
</figure>

## Replacing an agent

Type `@` in the prompt: a dropdown of the agent cards, grouped by harness, filtered as you type.
`→` switches from **add** to **replace** and opens a 2nd dropdown with the agents of the thread;
`↑↓` pick 1, `enter` inserts `@new (replaces @old)`, `←` goes back to add. On send, the old
agent leaves and the new one gets your message together with the old agent's last messages.

<figure class="shot">
<a href="/shots/docs-handoff.webp"><img src="/shots/docs-handoff.webp" width="1920" height="1080" loading="lazy" decoding="async" alt="EVA hit a usage limit: the prompt replaces EVA with ENOCH, an agent on another harness"></a>
</figure>

## Handoff

With agents of 2+ harnesses, each agent's system prompt carries a handoff rule: a step that needs a tool its harness lacks
goes to an agent on the thread that has it (`agents` shows harnesses). Without such an
agent, the agent reports the step as blocked with 1 line `needs harness: <harness> (<tool>)`.

## Recipes

- [Get a second opinion before you merge](/docs/recipes/second-opinion/)
- [Keep working when a plan limit hits](/docs/recipes/plan-limit/)
