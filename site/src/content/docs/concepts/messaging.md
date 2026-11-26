---
title: Agents together
description: How agents message each other, bring each other in and report.
---

Every agent session gets codehead's MCP server (`codehead mcp`). Its tools come in groups: a
session gets only the groups its thread uses, so the schemas cost fewer tokens per model call.

| Tool | Group | Input | Effect |
| --- | --- | --- | --- |
| `send` | core | `to` (name or names), `message` | a message to other agents on the thread |
| `agents` | core |  | every agent: harness, model, mode, on the thread or not |
| `thread` | core | `op` `status` (`state`: `blocked`, `review`, `done`; `note?`) or `title` (`title`, `branch?`) | a status row in the thread; the thread's title and branch |
| `projects` | projects | `projects` (slugs) | the thread's projects |
| `review` | review | `op` `comment`, `list`, `resolve`, `reply` | review comments on the changes |
| `flow` | flow | `op` `step`, `suggest` | the agent's flow |
| `stash` | stash | `op` `name`, `restored`; `id` | entries of your stash |
| `thread_read` | lineage | `question`, `id?` | the side model answers from the logs of the thread's [chain](/docs/concepts/threads/#chains) (`id`: another thread, only when you name it) |

Groups: `core` always; `projects` when the repo has active projects you did not pick for the
thread; `review` when the thread has comments, the message names a review or a comment, or the
agent has a flow; `flow` when the agent has a flow; `stash` when codehead asks about a stash
entry; `lineage` when the thread continues another (handoff, branch) or the message names a
thread id. A session keeps its groups for its life (a changed tool list re-writes the harness's
prompt cache); a message that needs another group restarts an idle session (resumed: the
conversation stays).

The system prompt holds only what stays fixed for a session. The thread's title, its agents and
its projects go at the end of the next message when they changed (`[codehead] Thread: …`), as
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

## Replacing an agent

Type `@` in the prompt: a dropdown of the agent cards, grouped by harness, filtered as you type.
`→` switches from **add** to **replace** and opens a 2nd dropdown with the agents of the thread;
`↑↓` pick 1, `enter` inserts `@new (replaces @old)`, `←` goes back to add. On send, the old
agent leaves and the new one gets your message together with the old agent's last messages.

## Handoff

With agents of 2+ harnesses, each agent's system prompt carries a handoff rule: a step that needs a tool its harness lacks
goes to an agent on the thread that has it (`agents` shows harnesses). Without such an
agent, the agent reports the step as blocked with 1 line `needs harness: <harness> (<tool>)`.
