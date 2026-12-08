---
title: Introduction
description: A terminal UI for coding agents. What it does and how a thread works.
---

<!-- DRAFT 2026-11-28: copy by an agent, the owner rewrites it before a deploy -->

codehead is a terminal UI for coding agents, for developers who work with agents and do not
want to hand over their thinking. It runs the agents in your terminal, runs your tests, linters and
benchmarks against what they wrote, and sorts the diff so you read the risky part first.

You write the task, with notes and context, pick the agents and the branch, and codehead starts
a **thread**: the task and everything its agents do about it. You follow the thread in the same
terminal, answer the agents' questions, and steer them with more messages.

codehead runs the agents itself, on the coding agent you already use: Claude Code, Codex,
OpenCode, Goose, Cursor, Pi, Oh My Pi, Devin, Grok Build, Kimi Code, Amp, Hermes Agent or
OpenClaw ([the list](/docs/requirements/#a-harness)). 1 thread can mix harnesses. Each agent is a
session of its harness that codehead starts, feeds and listens to.

## What you get

- **Task form**: title, prompt, notes from your notes folder, agents, branch or worktree.
- **Thread view**: the agents and the thread's cost on top, the live stream of messages, tool
  runs, thoughts and questions, your prompt.
- **Questions**: permission requests and agent questions in the stream, answered with a few keys.
- **Named agents**: a model, a mode, an output style and an avatar, 1 TOML file per agent.
- **Agents together**: agents message each other and bring each other into the thread.
- **Checks**: your tests, lint, types and format commands and 2 scanners, run by codehead after
  each turn that changed files; your benchmarks when a change touches their `paths` and before ship. See [review](/docs/concepts/review/#the-evidence-ledger).
- **Changes view**: the diff sorted by risk, comments on lines, files marked read, a ship gate.
- **Sandbox**: every agent process in an OS sandbox by default. See
  [agents](/docs/concepts/agents/#sandbox).
- **Threads tab**: threads, worktrees and recent Claude Code sessions to continue.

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
