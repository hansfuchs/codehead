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

An agent on a local model: harness `opencode`, model `<endpoint>/<model>`. codehead writes the
OpenCode provider config itself (OpenCode 1.x and 2.x formats) and points `OPENCODE_CONFIG` at it:
0 OpenCode config to edit.

### OpenCode + llama.cpp

1. Start `llama-server` with an alias and tool calls on:

   ```sh
   llama-server --model model.gguf --alias local-model --host 127.0.0.1 --port 8080 --jinja --n-gpu-layers 999 --ctx-size 131072
   ```

2. The agent, `local.toml` in the agents dir:

   ```toml
   harness = "opencode"
   model = "llamacpp/local-model"
   ```

The same for every endpoint: `ollama/qwen3-coder:30b`, `lmstudio/openai/gpt-oss-20b`,
`gpu/Qwen/Qwen3-Coder-30B-A3B-Instruct`. The model dropdown of the agent form lists the models of
every endpoint that answers.

What codehead sets for such an agent:

- the provider: the endpoint's URL, its key (`{env:CODEHEAD_API_KEY_<NAME>}`), the model with
  tool calls on.
- the context window: llama.cpp's `n_ctx` (`/props`); output limit 1/8 of it, max. 8192. Other
  servers: OpenCode's default.
- the MCP servers (codehead's own, the agent's) in the same file with `codemode: false`: the
  tools go to the model as tools. Behind OpenCode's Code Mode (`execute`), local models write
  broken calls.
- your own `OPENCODE_CONFIG`, when set, wins: codehead writes 0 file then.

### Goose, Oh My Pi

Goose (`goose configure` → provider, host, model) and Oh My Pi (its model settings) keep their own
provider config: set the endpoint there, then `harness = "goose"` or `"omp"` and the model id as
the harness lists it.

### A fully local setup

```toml
# ~/.config/codehead.toml
agent = "local"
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
