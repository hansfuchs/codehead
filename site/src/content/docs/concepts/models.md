---
title: Models
description: Side jobs on any harness or an OpenAI-compatible server. Local models for agents.
---

codehead has 0 favorite model. Agents run on the harness you give them; codehead's own model
calls (side jobs) run on the lead agent's harness, else the 1st installed one, or on any OpenAI-compatible server.
0 harness is required for side jobs: Ollama alone is enough.

## Side jobs

| Job | Setting | What it does | Reads files |
| --- | --- | --- | --- |
| Classifier | `classify` | Changes view tabs (critical · high · medium · low) and order | no |
| Reviewer | `review` | Changes view `V`: findings per line | yes (harness only) |
| Commit drafts | `commit` | Messages of `> ship` and the changes view | no |
| Handoff | `handoff` | `> handoff` documents, `> compact` summaries, reads of earlier threads | no |
| Workers | `workers` | The `workers` MCP tool: read-only research with citations | yes (harness required) |

Each setting takes 1 of these values:

| Value | Runs on |
| --- | --- |
| empty (default) | the 1st installed harness, its cheapest model (a job of a thread: its lead agent's harness and account; a thread of a [space](/docs/concepts/spaces/): its subscriptions only) |
| `<harness>` | that harness, its cheapest model: `codex`, `opencode` |
| `<harness>:<model>` | that harness and model: `claude:haiku`, `codex:gpt-5-mini`, `opencode:ollama/qwen3-coder:30b` |
| `api:<endpoint>:<model>` | an OpenAI-compatible server, 0 harness: `api:ollama:qwen3-coder:30b` |
| an agent's name | that agent's harness and ACP command, the cheapest model |
| `off` | 0 runs: path rules (classifier), 0 reviews, 0 drafts |

The cheapest model of a harness: `[harness.<name>] side`, else `haiku` (Claude Code), else the
1st model of the harness's list with `mini`, `flash`, `nano`, `lite`, `small` or `fast` in its
id, else the harness's default.

How each harness runs a side job:

- **Claude Code**: `claude -p`, 0 settings, 0 MCP servers, structured output.
- **Codex**: `codex exec`, read-only sandbox, `--output-schema`.
- **Every other harness**: 1 ACP session in the worktree (`session/new`, the model,
  1 `session/prompt`). Read tools allowed for the reviewer and workers; every other permission
  request rejected.

### Endpoints: OpenAI-compatible servers

An endpoint is a model server that speaks the OpenAI API (`/chat/completions`, `/models`):
llama.cpp's `llama-server`, Ollama, LM Studio, vLLM, or a hosted one. 4 have a name already:

| Name | URL |
| --- | --- |
| `llamacpp` | `http://127.0.0.1:8080/v1` |
| `ollama` | `http://localhost:11434/v1` |
| `lmstudio` | `http://localhost:1234/v1` |
| `vllm` | `http://localhost:8000/v1` |

More, or another port: the `endpoints` setting (a name there replaces the preset).

```toml
# ~/.config/codehead.toml
endpoints = "gpu=http://gpu.lan:8000/v1, work=https://llm.example.com/v1"
```

`api:<endpoint>:<model>` sends 1 `POST <endpoint>/chat/completions` (over `curl`), with a JSON
schema in `response_format` where the job needs structured output. The endpoint: a name, or a URL
with a path. The model keeps its own `:` and `/`.

```toml
classify = "api:llamacpp:local-model"   # llama-server --alias local-model
review = "api:gpu:Qwen/Qwen3-Coder-30B-A3B-Instruct"
commit = "api:ollama:qwen3-coder:30b"
```

A server with a key: `$CODEHEAD_API_KEY_<NAME>` (`CODEHEAD_API_KEY_WORK`), else
`$CODEHEAD_API_KEY`. codehead sends it as `Authorization: Bearer`, from a 0600 file, never on the
command line.

An `api:` runner reads 0 files: the reviewer sees the diff only, and `workers` needs a harness
(0 harness: `workers = off`).

Check who runs what, and 1 call per job:

```sh
codehead side-jobs --check
```

## Model lists

codehead ships 0 model list: each harness says itself which models it has, per
[account](/docs/concepts/agents/). A model released today is in the agent form today, without an
update of codehead.

| Harness | Its list comes from |
| --- | --- |
| Claude Code | its own answer to `initialize` (0 prompt sent, 0 tokens) |
| Codex | `codex app-server`: `model/list`, else its models cache |
| OpenCode | `opencode models`, plus your [endpoints](#endpoints-openai-compatible-servers) |
| Every other ACP harness | the models of a probe session |

codehead reads the lists of your agents' logins again in the background: it looks once an hour,
and the agent form shows the last list at once. A failed read keeps the last list. The `models`
setting overrides the rows of Claude Code.

A harness that is itself too old for a model does not list it: update the harness.

### New versions

- **An alias** (`opus`) is always the newest version: 0 to do. The card shows the exact one
  (`Opus 5.6`).
- **A full id** (`claude-opus-5-5`) stays until you say so. Its card in settings → agents shows
  `↑ 5.6`: `u` (or a click on the mark) upgrades this agent, `U` every agent shown. Idle sessions
  go on with the new model; busy ones keep the old one until they restart (the message names them). `z` undoes the last upgrade, of
  1 agent or of all.
- **A version you do not want**: `x` skips it for this agent. 0 mark, and `U` leaves the agent
  alone, until the next version. `x` again brings the offer back.
- **A pin with `[1m]`** (`claude-opus-5-5[1m]`) gets an offer only when Claude Code lists a newer
  `[1m]` id: codehead does not guess whether a new model has the long context.

codehead never changes a model on its own. A new model that concerns one of your agents gives
1 message, once.

## Plan limits

A plan window of an agent's harness at 100 % (the agent stopped on a usage limit, or its turn
ended at 100 %): the thread view offers an agent on another harness with room left.
`ctrl+.` → `r`: that agent takes over (as `@agent` → ⇄ replace: the old one leaves, the new one gets
its last messages). Else codehead resumes the agent when the window resets.

## Local models for agents

An agent on a local model: harness `opencode`, model `<endpoint>/<model>`
(`llamacpp/local-model`). codehead writes the OpenCode provider config itself: 0 OpenCode config
to edit. The walkthrough, what codehead writes, troubleshooting:
[local agents with OpenCode](/docs/guides/local-agents/).

### Goose, Oh My Pi

Goose (`goose configure` → provider, host, model) and Oh My Pi (its model settings) keep their own
provider config: set the endpoint there, then `harness = "goose"` or `"omp"` and the model id as
the harness lists it.

### A fully local setup

```toml
# ~/.config/codehead.toml
workers = "local"                       # the default would also be local's harness
classify = "api:llamacpp:local-model"   # 0 harness process per classify call
review = "api:llamacpp:local-model"
commit = "api:llamacpp:local-model"
handoff = "api:llamacpp:local-model"
```

Unset side jobs run on `local`'s harness (OpenCode) with its cheapest model; with
`[harness.opencode] side = "llamacpp/local-model"` they stay on that model.

Small local models write weaker reviews than frontier models. The reviewer's findings are a
reading aid: every line still gets read.

## Recipes

- [Cut the cost of a long thread](/docs/recipes/cut-cost/)
- [Keep working when a plan limit hits](/docs/recipes/plan-limit/)
