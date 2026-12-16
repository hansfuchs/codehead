---
title: Local agents with OpenCode
description: An agent on a model on your own machine, through OpenCode. llama.cpp, Ollama, LM Studio, vLLM.
---

A local agent runs on a model server on your machine (or your LAN): 0 tokens leave it, 0 plan
limits. codehead drives it through [OpenCode](https://opencode.ai) over the Agent Client
Protocol, like every other harness. You start the model server and name the model; codehead
writes the OpenCode config.

## What you need

- **OpenCode** 1.x or 2.x on `PATH`: `curl -fsSL https://opencode.ai/install | bash`.
- **A model server** that speaks the OpenAI API: llama.cpp's `llama-server`, Ollama, LM Studio
  or vLLM.
- **A model with tool calls**: an agent reads, edits and runs commands through tools. A model
  without a tool-call chat template answers but never acts.
- **Context**: OpenCode's system prompt and tools take about 10k tokens before your first word.
  Give the server 32k at least; 64k-128k for real tasks.

## 1. Start the model server

codehead knows 4 servers by name, on their default ports:

| Name | URL | Start |
| --- | --- | --- |
| `llamacpp` | `http://127.0.0.1:8080/v1` | `llama-server --alias <model> --port 8080 --jinja …` |
| `ollama` | `http://localhost:11434/v1` | `ollama serve`, `ollama pull <model>` |
| `lmstudio` | `http://localhost:1234/v1` | LM Studio → Developer → start server |
| `vllm` | `http://localhost:8000/v1` | `vllm serve <model> --enable-auto-tool-choice --tool-call-parser <parser>` |

llama.cpp, the example of this guide:

```sh
llama-server --model ~/models/gemma-4-12b-it-Q8_0.gguf --alias local-model \
  --host 127.0.0.1 --port 8080 --jinja --n-gpu-layers 999 --ctx-size 131072 \
  --flash-attn on --cache-type-k q8_0 --cache-type-v q8_0
```

- `--alias local-model`: the model's name in the API, and so in codehead.
- `--jinja`: the model's chat template, with its tool calls. Without it: 0 tool calls.
- `--ctx-size`: the context window. codehead reads it from the server and tells OpenCode.
- `--cache-type-k/v q8_0`: half the KV cache memory: a bigger context fits in VRAM.

Check that it answers:

```sh
curl -s http://127.0.0.1:8080/v1/models
```

Another host or port: name it in the `endpoints` setting (a name there replaces the preset):

```toml
# ~/.config/codehead.toml
endpoints = "gpu=http://gpu.lan:8000/v1, llamacpp=http://127.0.0.1:9931/v1"
```

## 2. Create the agent

The model of a local agent is `<endpoint>/<model>`: the server's name, then the model id it
serves.

In the settings (`F4` on the start screen), sub-tab **agents**: a new agent, harness `opencode`, then the model
dropdown. It lists the models of every server that answers (`llamacpp/local-model`), next to
OpenCode's own. Or type the harness field as `opencode/llamacpp/local-model`.

Or write the file, `~/.config/codehead/agents/local.toml` (with a home repo:
`<home repo>/codehead/agents/local.toml`):

```toml
harness = "opencode"
model = "llamacpp/local-model"
mode = "autopilot"
```

More examples:

| Server | `model` |
| --- | --- |
| llama.cpp, `--alias local-model` | `llamacpp/local-model` |
| Ollama | `ollama/qwen3-coder:30b` |
| LM Studio | `lmstudio/openai/gpt-oss-20b` |
| `gpu` of the `endpoints` setting | `gpu/Qwen/Qwen3-Coder-30B-A3B-Instruct` |

The model id keeps its own `:` and `/`.

## 3. Use it

Like any agent: pick it on the new tab, or `@local` in a thread (it joins). Its card shows the
model it runs on; the tokens box shows its context against the server's window.

Mix it with other agents: a cloud agent plans and reviews, the local one implements, or the
other way round. `send` between them works the same.

## 4. Side jobs on the same server (optional)

codehead's own model calls (classifier, reviewer, commit drafts, `> handoff`) run on the default
agent's harness. With `agent = "local"` they run on the local agent's harness. Or call the server
directly, 0 OpenCode process per call:

```toml
# ~/.config/codehead.toml
agent = "local"
classify = "api:llamacpp:local-model"
review = "api:llamacpp:local-model"
commit = "api:llamacpp:local-model"
handoff = "api:llamacpp:local-model"
```

Check every job, 1 small call each:

```sh
codehead side-jobs --check
```

More: [models](/docs/concepts/models/#side-jobs).

## What codehead does for you

For an OpenCode agent whose model names an endpoint, codehead writes 1 OpenCode config per agent
and thread, `~/.local/share/codehead/threads/<id>/opencode-<agent>.json`, and starts OpenCode
with `OPENCODE_CONFIG` pointing at it:

- **The provider**: the endpoint's URL, the model, tool calls on. The format of the installed
  OpenCode (2.x: `providers` + `package`; 1.x: `provider` + `npm`).
- **The context window**: llama.cpp's `n_ctx` (`GET /props`), output limit 1/8 of it (max. 8192).
  OpenCode compacts by it. Other servers: OpenCode's default.
- **The MCP servers** (codehead's own, the agent's) with `codemode: false`. OpenCode 2.x puts MCP
  tools behind Code Mode (1 `execute` tool, JavaScript inside) by default; local models write
  broken calls there. With `codemode: false` each tool goes to the model as a tool.
- **The key**, for a server that wants one: `{env:CODEHEAD_API_KEY_<NAME>}`, else
  `{env:CODEHEAD_API_KEY}`: the value stays in your env, never in the file.

Your global OpenCode config (`~/.config/opencode/`) still loads: its providers and settings stay.

## Your own OpenCode config

Already have an OpenCode config for your server? Set `OPENCODE_CONFIG` before you start
codehead: codehead then writes 0 file, your config wins. Name the model as your config does
(`local/local-model` for a provider `local`), and set `codemode: false` on your MCP servers
yourself. codehead passes its own MCP server over ACP then, so its tools stay behind Code Mode.

## Troubleshooting

| Symptom | Cause | Fix |
| --- | --- | --- |
| The model is missing in the dropdown | The server is down, or on another port | `curl <url>/models`; `r` in the dropdown reads again; another port: `endpoints` |
| The agent answers, never edits or runs | 0 tool calls: the chat template | llama.cpp: `--jinja`; vLLM: `--enable-auto-tool-choice --tool-call-parser …`; another model |
| Errors from `execute`, `Unknown identifier` | Code Mode: your own `OPENCODE_CONFIG` is set | Unset it (codehead writes the config), or `codemode: false` on your MCP servers |
| `context` errors, cut answers, `truncated = 1` in the server log | The window is too small for OpenCode's prompt + the task | A larger `--ctx-size`; q8_0 KV cache; `> compact` |
| Slow 1st turn | The server loads the model, fills its prompt cache | The 2nd turn reuses the cache (llama.cpp: `--cache-reuse 256`) |
| Wrong paths, invented files | A small model drifts | A larger model or quant; mode `supervised`; clear tasks with file paths |

The server's own log tells what it saw: requests, context use, crashes. llama.cpp prints it to
stdout; Ollama: `journalctl -u ollama` or its `serve` output.

## Limits

- Small local models are weaker than frontier models: more wrong turns, weaker reviews. Read the
  diff in the [changes view](/docs/dx/review/) like any agent's.
- OpenCode reports 0 $ for a local model: the tokens box counts tokens only.
- Goose and Oh My Pi keep their own provider config: set the server there, then
  `harness = "goose"` or `"omp"` and the model id as the harness lists it.
