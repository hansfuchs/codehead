---
title: Configuration
description: ~/.config/codehead.toml, key by key.
---

codehead reads `~/.config/codehead.toml` (`$CODEHEAD_CONFIG` overrides the path). Per key, the
environment variable wins over the file, the file over the default. The **settings** tab edits
the same file: `enter` edits a row, `enter` again saves it at once (`esc`: 0 change), `space` takes
the next option, `ctrl+d` sets the row back to its default, `ctrl+r` reads the file again.

```toml
notes  = "~/notes"                    # $CODEHEAD_NOTES
styles = "~/styles"                   # $CODEHEAD_STYLES
home   = "~/home"                     # $CODEHEAD_HOME_REPO
repo   = "~/projects/app"             # $CODEHEAD_REPO
prefix = "task"                       # $CODEHEAD_PREFIX
models = "opus,claude-opus-5-5"       # $CODEHEAD_MODELS
messages = "bubbles"                  # $CODEHEAD_MESSAGES
thoughts = "hidden"                   # $CODEHEAD_THOUGHTS
edits = "diff"                       # $CODEHEAD_EDITS
lean_code = "full"                   # $CODEHEAD_LEAN_CODE
density = "fix"                      # $CODEHEAD_DENSITY
comments = "note"                    # $CODEHEAD_COMMENTS
classify = ""                         # $CODEHEAD_CLASSIFY (empty: the lead agent's harness, else the 1st installed)
review = ""                           # $CODEHEAD_REVIEW
commit = ""                           # $CODEHEAD_COMMIT
handoff = ""                          # $CODEHEAD_HANDOFF
workers = ""                          # $CODEHEAD_WORKERS
endpoints = ""                        # $CODEHEAD_ENDPOINTS: name=url, … (OpenAI-compatible servers)
editor = "auto"                      # $CODEHEAD_EDITOR
code_editor = "auto"                 # $CODEHEAD_CODE_EDITOR
terminals = "right"
terminals_width = 0
terminals_height = 0
motion = "on"                        # $CODEHEAD_MOTION
sandbox = "os"                       # $CODEHEAD_SANDBOX
network = "on"                       # $CODEHEAD_NETWORK

[keys]
sidebar = "alt+t"                     # $CODEHEAD_SIDEBAR_KEY
quick   = "alt+m"                     # $CODEHEAD_QUICK_KEY
command = ">"                         # $CODEHEAD_COMMAND_KEY
notifications = "ctrl+n"              # config file only
terminal = "ctrl+t"

[colors]
scheme = "ember"                      # $CODEHEAD_SCHEME
accent = "#CC5C10"                    # overrides 1 color of the scheme

[harness.claude]
side = "haiku"                        # model of side jobs on this harness

[aliases]
"project:platform" = "~/projects/exampleorg/project/notes/platform/"

[prices."gpt-6.1-sol"]                # $ per 1M tokens of a model
input  = 1.25
cached = 0.125                        # cache reads (default: input)
output = 10.0
# cache_write = 1.25                  # cache writes (default: input)
```

| Key | Default | Meaning |
| --- | --- | --- |
| `notes` | `~/.local/share/codehead/notes` (a build from a checkout: its `notes/`) | notes root |
| `home` | unset | Home repo: a git repo with `AGENTS.md` (notes, other repos). Every agent gets its path in the system prompt and `$CODEHEAD_HOME_REPO`, so each harness reads the same rules |
| `repo` | unset | The repo the new tab's where rows start on, as if picked in the repo picker (a new branch + worktree first). Unset, or a dir in the repo codehead starts in: that repo, its current branch first. `-b` ignores it |
| `styles` | `~/.local/share/codehead/output-styles` (a build from a checkout: its `output-styles/`) | output styles folder |
| `prefix` | `task` | branch prefix for new branches |
| `models` | [Claude Code's own list](/docs/concepts/models/#model-lists) | Claude models in the agent form |
| `messages` | `bubbles` | Thread view messages: `bubbles` (boxes, your messages on the right) or `lines` (name badge, a bar in the agent's color) |
| `thoughts` | `hidden` | Agent thoughts in the thread view: `hidden`, `folded` (a click opens them) or `open` |
| `edits` | `diff` | What an agent gets told, before its next turn, of edits in its worktree it did not make: `off`, `files` (files and line ranges) or `diff` (also your diff, max. 150 lines) |
| `lean_code` | `full` | Code rules in the system prompt, new sessions only: `off`, `lite`, `full` or `ultra`. See [code quality](/docs/dx/code-quality/#lean-code) |
| `density` | `fix` | Blank lines between the steps of an agent's added code, a guard directly under its variable: `off`, `note` (the agent gets the places) or `fix` (codehead changes the blank lines after the turn). See [code quality](/docs/dx/code-quality/#density) |
| `comments` | `note` | Comments of an agent longer than 1 line or wider than the repo's width: `off` or `note` (the agent gets the places with its next message, once per comment). See [code quality](/docs/dx/code-quality/#one-line-comments) |
| `classify` | the lead agent's harness, else the 1st installed | Side job: changes view tabs and order. Sorts the changed files into critical / high / medium / low and groups them (1 call per set of paths, in the background; cached in `threads/<id>/rank.json`), `off`: path rules only. Values of every side job: [models](/docs/concepts/models/#side-jobs) |
| `review` | the lead agent's harness, else the 1st installed | Side job: changes view `V` reviews the branch diff (read-only tools on a harness) and returns findings (file, line, severity, title, body), kept in `threads/<id>/findings.json`; `off`: 0 reviews |
| `commit` | the lead agent's harness, else the 1st installed | Side job: commit message drafts of `> ship` and the changes view |
| `handoff` | the lead agent's harness, else the 1st installed | Side job: `> handoff` documents, `> compact` summaries, reads of earlier threads |
| `workers` | the lead agent's harness, else the 1st installed | Side job: the `workers` MCP tool (needs a harness: it reads files) |
| `endpoints` | the presets `llamacpp`, `ollama`, `lmstudio`, `vllm` | more OpenAI-compatible servers: `name=url, …`; side jobs `api:<name>:<model>`, OpenCode agents `<name>/<model>`. See [endpoints](/docs/concepts/models/#endpoints-openai-compatible-servers) |
| `harness.<name>.side` | Claude: `haiku`; others: a cheap model of the harness's list, else its default | the model of side jobs on that harness |
| `harness.<name>.login_env` | Claude, Hermes, OpenClaw: `CLAUDE_CODE_OAUTH_TOKEN`; Cursor: `AGENT_CLI_CREDENTIAL_STORE` | the variable that carries a hidden login into the sandbox, see [Agents → Sandbox](/docs/concepts/agents/#sandbox) |
| `rank` | unset | Old name of `classify`, read when `classify` is unset |
| `ports` | `auto` | Dev servers: `auto` (portless when it is on PATH), `portless`, or `block` (only the `$CODEHEAD_PORT` block). With portless, agents run `portless run <command>` and each worktree gets `https://<branch tail>.<app>.localhost`. A dev server of a sandboxed agent must listen on the thread's ports (`$PORT`, `$CODEHEAD_PORT` to +9): codehead forwards those from your `127.0.0.1` into the sandbox |
| `previews` | `auto` | Files view: images and a pdf's page 1 drawn as images. `auto`: the protocol from the terminal's `TERM` / `TERM_PROGRAM` (Ghostty, kitty: kitty; Rio, iTerm2, WezTerm: iterm2; foot, mlterm, contour: sixel; 0 in tmux, zellij, screen). `kitty`, `iterm2`, `sixel`: that protocol. `off`: text previews only. pdf: `pdftoppm` (poppler), else `sips` (macOS). Applies at once |
| `editor` | `auto` | The IDE of `e` (changes, files view) and menu → IDE when the code tab has no editor (`code_editor = "off"`, or 0 Helix and 0 Neovim), and for a file in another checkout: `auto` (VS Code, VSCodium, Cursor, Zed, JetBrains: the 1st found), a command (`code`, `cursor`, `zed`, `idea` …), a path, or `terminal` ($VISUAL / $EDITOR full screen in codehead's terminal, at the line). Trust codehead's worktrees dir once in the IDE: every worktree under it is trusted |
| `code_editor` | `auto` | The editor of the [code tab](/docs/dx/code-tab/): `auto` (Helix, else Neovim), `hx`, `nvim`, a command line, or `off`. `codehead` opens the thread you opened last; with 0 such thread, the code tab (an editor and 1+ threads), else the new-thread form |
| `terminals` | `right` | Where the terminals open: `right`, a column beside the editor, or `bottom`. In the app: `alt+m p`. |
| `terminals_width` | `0` | Columns the right column has more (or fewer) than its own width. In the app: drag its edge. |
| `terminals_height` | `0` | Rows the bottom panel has more (or fewer) than its own height. In the app: drag its edge. |
| `motion` | `on` | Animations (avatars, waves, spinners, morphs): `on` or `off` (every figure stands still). Applies at once |
| `sandbox` | `os` | The agents' sandbox: `os` (every harness process in bubblewrap on Linux, Seatbelt on macOS; see [Agents → Sandbox](/docs/concepts/agents/#sandbox)) or `off` (0 sandbox; every agent card shows `⚠ unsandboxed`). Applies to the next session |
| `network` | `on` | Sandboxed agents' network, always through codehead's proxy: `on` (every public host; localhost and private addresses only when `network_allow` names them) or `allow` (only the hosts of `network_allow` and the harnesses' own APIs). Linux: the sandbox has 0 other network |
| `network_allow` | none | Hosts of `network = "allow"`, and the local hosts `network = "on"` may reach, space or comma separated: `crates.io` (that host), `*.npmjs.org` (its sub hosts), `.github.com` (both) |
| `sandbox_access` | `read` | What sandboxed agents get outside their thread's checkouts: `read` (read everywhere, write only the checkouts, temp, caches and the harness's state), `private` (other repos and other threads' worktrees hidden too) or `open` (read + write everywhere). Secrets stay hidden in all 3. A repo's or a thread's own access (the access panel) goes on top |
| `sandbox_write` | none | More paths sandboxed agents write in, space separated (this device) |
| `sandbox_read` | none | Paths a sandboxed agent reads but never writes, space separated (this device) |
| `setup_read` | none | Paths the setup script of a worktree reads in its sandbox. `.env`: relative to the main checkout. Every other path: blocked |
| `container_image` | `mcr.microsoft.com/devcontainers/base:ubuntu` | Image of the sandbox container for a repo with 0 `.devcontainer/` |
| `sandbox_deny` | none | More paths 0 sandboxed agent reads, space separated (this device) |
| `[keys] sidebar` | `alt+t` | opens the threads popup, again: closes it. `F7`-`F12`, `ctrl+<letter>`, `alt+<letter>`; it works in the code tab's editor too, so pick a key the editor does not need. A key codehead binds to something else is refused, also from the environment |
| `[keys] quick` | `alt+m` | the quick commands, the same rules |
| `[keys] command` | `>` | the char that opens the command dropdown in a prompt: 1 symbol |
| `[keys] notifications` | `ctrl+n` | the notifications list (outside the code tab's editor), the same rules as `sidebar` |
| `[keys] terminal` | `ctrl+t` | Between the editor and the terminal. The 1st press opens one. |
| `[colors] scheme` | `ember`; a terminal with a light background: `paper` | color preset: `ember` (dark brown, burnt orange accent), `lavender` (violet grays, pastel lavender accent), `coral` (cool grays, coral accent), `amber` (warm paper, amber accent) or `paper` (light background). Helix in the code tab [follows it](/docs/dx/code-tab/#colors) |
| `[colors] <name>` | the scheme's | `#RRGGBB` for 1 slot (base16 / catppuccin model): `base`, `surface0`-`surface2`, `overlay0`, `subtext0`, `text`, `accent`, `on_accent`, `red`, `peach`, `yellow`, `green`, `teal`, `sky`, `mauve`. Old names still work: `panel` → `surface0`, `hover` → `surface1`, `muted` → `subtext0`, `line` → `overlay0`, `ok` → `green`, `danger` → `red`, `warn` → `yellow` |
| `[aliases]` | none | short names for directories, see [aliases](/docs/dx/notes/#path-aliases) |
| `[prices."<model>"]` | none | $ per 1M tokens of a model: `input`, `output` (required), `cached`, `cache_write` (default: `input`). Prices the turns of harnesses that report 0 $: Codex always, ACP agents unless their `usage_update` carries a USD cost. The model name as the harness reports it; `provider/model` also finds `model`. 0 entry: the turn costs 0 $. codehead ships 0 prices. Read when an agent's session starts; the settings tab leaves the table as it is |

Agents have their own files: see [agents](/docs/concepts/agents/). An agent's `space` key
(`space = "work"`: works in that space only; unset: any space) ties it to a
[space](/docs/concepts/spaces/).

Spaces have their own files too: `~/.config/codehead/spaces/<id>.toml`, 1 per space, edited by
settings › spaces and `codehead space`. See [the space file](/docs/concepts/spaces/#the-space-file).
A missing `spaces` dir gets the shipped `personal` and `work`; an empty one means 0 spaces.
With a space, its `home` replaces the setting `home` for its threads.
