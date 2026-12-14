---
title: Files
description: The files codehead reads and writes, with paths.
---

<!-- DRAFT 2026-11-28: copy by an agent, the owner rewrites it before a deploy -->

| Path | Content |
| --- | --- |
| `~/.config/codehead.toml` | configuration |
| `~/.config/codehead/agents/<name>.toml` | 1 agent |
| `~/.config/codehead/spaces/<id>.toml` | 1 [space](/docs/concepts/spaces/) |
| `~/.local/share/codehead/spaces/<id>/claude` | a space's Claude Code state dir (`CLAUDE_CONFIG_DIR`) |
| `~/.local/share/codehead/threads/<id>/thread.json` | a thread: title, task, dir, agents, sessions |
| `~/.local/share/codehead/threads/<id>/events.jsonl` | everything that happened on the thread |
| `~/.local/share/codehead/threads/<id>/ledger.json` | the evidence ledger: checks codehead ran, exit codes, counts, overrides |
| `~/.local/share/codehead/checks/<repo>/` | base worktree + cached base results per commit |
| `<repo>/.codehead/checks.toml` | the repo's confirmed check commands (git-tracked) |
| `<repo>/.codehead/bench.toml` | the repo's confirmed benches (git-tracked) |
| `~/.local/share/codehead/bench/<repo>/` | bench checkouts: `base` (+ its builds per commit), `threads/<id>` (a branch snapshot) |
| `~/.local/share/codehead/limits.json` | plan usage windows, as the last session saw them |
| `~/.local/share/codehead/worktrees/<repo>/<branch>` | worktrees codehead made |
| `~/.local/share/codehead/logs/` | host logs (`host-<id>.log`), `view.log` |
| `~/.local/share/codehead/paste/` | pasted images and long texts |
| `$XDG_RUNTIME_DIR/codehead/<id>.sock` | a running host's socket |
| `~/.cache/codehead/drafts` | unsent tasks |
| `~/.cache/codehead/seen.json` | unread state of the thread rows |
| `~/.cache/codehead/release` | daily update check cache |
| `~/.cache/codehead/keys.log` | key events, with `CODEHEAD_KEYLOG=1` |
| `~/.claude/projects/…/<session>.jsonl` | Claude Code's own transcripts of the agents' sessions |

`$CODEHEAD_HOME` replaces `~/.local/share/codehead`, `$XDG_CONFIG_HOME` and
`$XDG_DATA_HOME` move their parts.
