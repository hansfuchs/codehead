---
title: Models
description: Side jobs on any harness or an OpenAI-compatible server. Local models for agents.
---

codehead has 0 favorite model. Agents run on the harness you give them; codehead's own model
calls (side jobs) run on the harness of your default agent, or on any OpenAI-compatible server.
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
| empty (default) | the default agent's harness (`agent`, else `amon`, else the 1st agent; 0 agent: the 1st installed harness), its cheapest model |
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

### OpenAI-compatible servers

`api:<endpoint>:<model>` sends 1 `POST <endpoint>/chat/completions` (over `curl`), with a JSON
schema in `response_format` where the job needs structured output. The endpoint is a name or a URL
with a path:

| Name | URL |
| --- | --- |
| `ollama` | `http://localhost:11434/v1` |
| `lmstudio` | `http://localhost:1234/v1` |
| `vllm` | `http://localhost:8000/v1` |
| `llamacpp` | `http://localhost:8080/v1` |

```toml
# ~/.config/codehead.toml
classify = "api:ollama:qwen3-coder:30b"
review = "api:http://gpu.lan:8000/v1:Qwen/Qwen3-Coder-30B-A3B-Instruct"
commit = "api:lmstudio:openai/gpt-oss-20b"
```

The model keeps its own `:` and `/`. A hosted server with a key: set `$CODEHEAD_API_KEY`
(codehead sends it as `Authorization: Bearer`, from a 0600 file, never on the command line).

An `api:` runner reads 0 files: the reviewer sees the diff only, and `workers` needs a harness
(0 harness: `workers = off`).

Check who runs what, and 1 call per job:

```sh
codehead side-jobs --check
```

## Model lists

The model dropdown of the agent form reads each harness's own list: Codex its models cache,
OpenCode `opencode models`, every other ACP harness the models of a probe session. Claude Code:
the models of its ACP adapter (`claude-agent-acp`) where it is installed, else the aliases
(`fable`, `opus`, `sonnet`, `haiku`). The `models` setting overrides the Claude Code list.

## Plan limits

A plan window of an agent's harness at 100 % (the agent stopped on a usage limit, or its turn
ended at 100 %): the thread view offers an agent on another harness with room left.
`alt+r`: that agent takes over (as `@agent` → ⇄ replace: the old one leaves, the new one gets
its last messages). Else codehead resumes the agent when the window resets.

## Local models for agents

An agent on a local model: a harness that speaks to Ollama (or LM Studio, vLLM, llama.cpp),
the model in the agent's `harness` field.

### OpenCode + Ollama

1. Pull a model: `ollama pull qwen3-coder:30b`.
2. Add Ollama as a provider in `~/.config/opencode/opencode.json`:

   ```json
   {
     "$schema": "https://opencode.ai/config.json",
     "provider": {
       "ollama": {
         "npm": "@ai-sdk/openai-compatible",
         "name": "Ollama",
         "options": { "baseURL": "http://localhost:11434/v1" },
         "models": { "qwen3-coder:30b": { "name": "Qwen3 Coder 30B" } }
       }
     }
   }
   ```

3. The agent, `<data dir>/agents/local.toml`:

   ```toml
   harness = "opencode"
   model = "ollama/qwen3-coder:30b"
   ```

### Goose + Ollama

1. `goose configure` → provider **Ollama**, host `http://localhost:11434`, the model.
2. The agent: `harness = "goose"`, `model = "qwen3-coder:30b"`.

### Oh My Pi + Ollama

1. Add Ollama as a provider in omp's model settings ([omp.sh](https://omp.sh)).
2. The agent: `harness = "omp"`, the model id as omp lists it.

A provider you add to the harness shows up in the model dropdown of the agent form (see
[model lists](#model-lists)).

### A fully local setup

```toml
# ~/.config/codehead.toml
agent = "local"
workers = "local"                       # the default would also be local's harness
classify = "api:ollama:qwen3-coder:30b" # 0 harness process per classify call
```

Unset side jobs run on `local`'s harness (OpenCode) with its cheapest model; with
`[harness.opencode] side = "ollama/qwen3-coder:30b"` they stay on that model.

Small local models write weaker reviews than frontier models. The reviewer's findings are a
reading aid: every line still gets read.
