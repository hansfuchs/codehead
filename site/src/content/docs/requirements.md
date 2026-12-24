---
title: Requirements
description: What codehead needs on your machine.
---

## A harness

codehead's agents run on a **harness**: a coding agent's own CLI. Install at least 1, log it
in once, and keep it on your `PATH`. Claude Code runs as `claude -p` (stream-json), Codex as
`codex app-server`; every other harness runs over the [Agent Client Protocol](https://agentclientprotocol.com).

| Harness | Name | codehead runs | Install |
| --- | --- | --- | --- |
| Claude Code | `claude` | `claude -p` (stream-json) | `curl -fsSL https://claude.ai/install.sh \| bash` |
| Codex | `codex` | `codex app-server` | `npm i -g @openai/codex` |
| OpenCode | `opencode` | `opencode acp` | `npm i -g opencode-ai` |
| Goose | `goose` | `goose acp` | [goose-docs.ai](https://goose-docs.ai/docs/getting-started/installation/) |
| Cursor | `cursor` | `cursor-agent acp` | `curl https://cursor.com/install -fsS \| bash` |
| Pi | `pi` | `pi-acp` | `npm i -g @earendil-works/pi-coding-agent pi-acp` |
| Oh My Pi | `omp` | `omp acp` | [omp.sh](https://omp.sh) |
| Devin | `devin` | `devin acp` | [docs.devin.ai/cli](https://docs.devin.ai/cli) |
| Grok Build | `grok` | `grok agent stdio` | [docs.x.ai](https://docs.x.ai/build/overview) |
| Kimi Code | `kimi` | `kimi acp` | [kimi.ai](https://kimi.ai/download) |
| Amp | `amp` | `amp-acp` | `npm i -g @sourcegraph/amp amp-acp` |
| Hermes Agent | `hermes` | `hermes-acp` | [hermes-agent.nousresearch.com](https://hermes-agent.nousresearch.com) |
| OpenClaw | `openclaw` | `openclaw acp` | [docs.openclaw.ai](https://docs.openclaw.ai/start/getting-started) |
| Gemini CLI | `gemini` | `gemini --acp` | `npm i -g @google/gemini-cli` |
| Copilot CLI | `copilot` | `copilot --acp` | `npm i -g @github/copilot` |
| Kiro | `kiro` | `kiro-cli acp` | [kiro.dev/cli](https://kiro.dev/cli) |
| Droid | `droid` | `droid exec --output-format acp-daemon` | `curl -fsSL https://app.factory.ai/cli \| sh` |
| Mistral Vibe | `vibe` | `vibe-acp` | `uv tool install mistral-vibe` |
| Muse Code | `muse` | `muse acp` (`MUSE_EXPERIMENTAL_ACP=on`) | [dev.meta.ai](https://dev.meta.ai/docs/muse-code) |

Another command for a harness: `$CODEHEAD_ACP_<NAME>` (`CODEHEAD_ACP_PI="npx pi-acp"`), or
`command` in the agent's file. Settings (`F4`) → **harnesses** shows which ones are installed and
the command codehead runs.

## System

- **OS**: Linux or macOS, x86_64 or arm64.
- **git**: for branches and worktrees.
- **Terminal**: true color. The kitty keyboard protocol (kitty, Ghostty, WezTerm, foot, …)
  enables ⌘ shortcuts, `ctrl+enter` and undo / redo keys.

## Sandbox

Every agent's harness runs in an OS sandbox (setting `sandbox = "os"`, the default):

- **Linux**: `bwrap` ([bubblewrap](https://github.com/containers/bubblewrap)), with
  unprivileged user namespaces on (the default of most distros). `apt install bubblewrap`,
  `dnf install bubblewrap`, `pacman -S bubblewrap`.
- **macOS**: Seatbelt (`/usr/bin/sandbox-exec`), part of the OS.
- **socat** (Linux, optional): Claude Code's own sandbox needs it. With it, Claude Code's
  sandbox runs inside codehead's as a 2nd layer; without it, only codehead's.

0 sandbox on the machine: the agents run, and every agent card shows `⚠ unsandboxed` in
yellow. See [Agents → Sandbox](/docs/concepts/agents/#sandbox). With 0 sandbox, a thread of a
[space](/docs/concepts/spaces/) cannot hide the other spaces.

What an agent sees of it: a blocked path shows once in the thread, and a change to git's config
waits for your yes.

<figure class="shot">
<a href="/shots/docs-sandbox.webp"><img src="/shots/docs-sandbox.webp" width="1920" height="1080" loading="lazy" decoding="async" alt="The sandbox blocked a write outside the worktree, and EVA asks to run a git config command: allow or deny"></a>
</figure>

## Optional

`codehead tools` prints which of these it found, and 1 install line per missing one. The
install script installs none by default; `codehead setup` asks, and
`codehead tools install` (the script's `--with-extras`) installs portless, helix, yazi, gitleaks,
osv-scanner and hyperfine: the ones that need 0 root ([installation](/docs/installation/#tools)).
A missing tool shows as a `system` notification (`ctrl+n`).

- **Clipboard** (Linux): `wl-clipboard` on Wayland, `xclip` or `xsel` on X11.
- **Editor**: `$VISUAL` or `$EDITOR` (default `nvim`, else `vi`), to edit notes.
- **IDE**: VS Code, VSCodium, Cursor, Zed or a JetBrains IDE (setting `editor`), for `e` (changes,
  files view) and menu → IDE when the code tab has no editor.
- **portless** (Node 24+): dev server URLs per worktree. `npm install -g portless`. `portless trust`
  (its local CA in the OS trust store; may ask for your password) is your call: `codehead setup`
  asks, `codehead tools trust` runs it later. Without it, browsers warn on `https://*.localhost`.
- **helix**: the editor of the code tab (Neovim works too). Missing: the tab stays empty, `e` opens your IDE.
- **yazi**: the file browser (menu → yazi, files view `ctrl+.`).
- **gitleaks**, **osv-scanner**: the ledger's secrets and deps checks. Missing: the check is skipped.
- **hyperfine** (≥ 1.19): the benches, base vs branch. Missing: the bench is skipped.
- **rtk**: filters tool output (tests, git, ls, …) before it reaches an agent's context: fewer
  tokens per tool call. Run `rtk init` per harness (`-g`, `--codex`, `--opencode`,
  `--agent cursor`, …); codehead calls the `rtk` binary, never bundles
  it. Kimi: rtk writes the project's `AGENTS.md`, so run `rtk init --agent kimi` per project. Install: [rtk-ai/rtk](https://github.com/rtk-ai/rtk).
- **curl**: side jobs on an OpenAI-compatible server (`api:` settings, see [models](/docs/concepts/models/)).
  Side jobs (classifier, reviewer, commit drafts, `> handoff`, workers) need 0 extra CLI: they
  run on the lead agent's harness, else the 1st installed one, or on Ollama, LM Studio, vLLM or llama.cpp.
- **gh**, logged in: pull requests and CI in the changes view (panel `ctrl+.` →
  **ship**); the install script checks each release's build provenance with it too.
- **glab**, logged in: the GitLab merge requests in the pull request list of the merge tab (the
  PR view itself reads GitHub; a merge request opens in the browser).
