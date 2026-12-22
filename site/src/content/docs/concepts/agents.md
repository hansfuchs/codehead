---
title: Agents
description: Named agents with a model, a mode, a style and a face.
---

An agent is a name, a [harness](/docs/requirements/#a-harness) and a profile, kept in 1 TOML
file: `~/.config/codehead/agents/<name>.toml`. Settings (`F4`) → **agents** edits the same file; its
harness field takes `harness[@account][/model]` (`claude/opus`, `claude@work/opus`, `codex/gpt-5.5`,
`opencode`).

```toml
harness = "claude"        # claude · codex · opencode · goose · cursor · pi · omp · devin · grok · kimi · amp · hermes · openclaw · gemini · copilot · kiro · droid · vibe · muse
space = "work"            # optional: works in this space only; unset: any space, see spaces
account = "work"          # optional: a subscription account, see below
model = "opus"            # an alias (always the newest) or a full model id (stays, `u` upgrades); unset: Claude Code's default
skip_model = "claude-opus-5-6"   # optional: a newer version it is not offered (`x`)
effort = "high"           # low · medium · high · xhigh · max
mode = "autopilot"        # autopilot · edits · supervised · plan
color = "glacier"         # 1 of 23 pastels, see below (0 yellow: yellow is a blocked agent)
style = "mecha"           # an output style, see below
voice = "Short, dry, exact."
prompt = """
Run the tests before you report done.
"""
sprite = { id = "geob:22 speed=0.5", rows = ["⣀⣤⡴⣶⣵⣄⡀", "⣿⢀⠎⠘⡄⠉⣹", "⢿⡧⠤⠤⢵⣴⢻", " ⠙⢄⡴⠾⠛⠁"] }
skills = ["review"]       # optional: the skills it loads
command = "npx pi-acp"    # optional, ACP harnesses: another command
sandbox = "off"           # optional: this agent runs 0 sandbox (card: ⚠ unsandboxed)
```

On an ACP harness, `model` goes to the agent as its model id (`session/set_model`), and the
agent's style, voice and instructions go in front of its 1st message.

## What each harness supports

| | Claude Code | Codex | The other 17 (ACP) |
| --- | --- | --- | --- |
| Tested | every day | wired, not tested end to end | wired, not tested end to end |
| codehead runs | `claude -p` | `codex app-server` | the harness's ACP mode |
| Continues a session after a restart | yes | yes | if it offers `loadSession` |
| Branches a conversation | yes | yes | if it offers `fork`; else a new session with the log |
| Asks you (questions, permissions) | yes | yes | permissions |
| Tokens | yes | yes | if it reports them |
| Cost in $ | yes | with your `[prices]` | if it reports it, else with your `[prices]` |
| Several accounts | yes | yes | Hermes, OpenClaw |

The commands and install lines per harness:
[requirements](/docs/requirements/#a-harness). `[prices]`:
[configuration](/docs/reference/configuration/).

## Subscription accounts

A personal plan and a work plan side by side: each agent runs on 1 login. An agent without
`account` runs on the harness's own login, as before. An agent with `account = "work"` runs
signed in to the account `work`, never to the harness's own login.

| Harness | Login of an account |
| --- | --- |
| claude, hermes, openclaw | a token of `claude setup-token`, in the keychain; sessions, settings, MCP servers, skills stay in `~/.claude` |
| codex | its own `CODEX_HOME` (`<data>/accounts/codex/<name>`): its login, sessions and history; `config.toml`, `AGENTS.md`, hooks, rules, skills linked from `~/.codex` at each start (anything else in their place moves aside to `<name>.replaced`) |
| others | 0 accounts |

Setup: type `claude@work` (or `codex@work/gpt-5.5`) in the agent form's harness field, then
save. A new account's browser sign-in runs right after the save, in the terminal: sign in with
the account of that plan (another account signed in there: a private window). Next agents
pick the account from the harness list (enter). `codehead account list | add | remove` does
the same from a shell.

Each account counts its own usage: its limits, its cost group, its fallback offer (a full
`claude@work` offers `claude`), its window warm-up. The sandbox hides every account's login
from the agents; a codex agent writes its own account's dir only. A token of `claude setup-token`
lasts 1 year: from 35 days before its end, the agent's log and `codehead account list` name
`codehead account add` (the same name again renews it; the next message runs on the new token).
An `apiKeyHelper` or an API key in the `env` of `~/.claude/settings.json` wins over an account's token: keep logins out of it.

With [spaces](/docs/concepts/spaces/), an account is a subscription of 1 space: the agent runs
on the subscription of its thread's space, and `account` only picks among 2+ subscriptions of
its harness there. settings › spaces › `+ Claude Code` / `+ Codex` signs a new one in; the
harness list then has 0 `@account` rows. A claude account of a space keeps its sessions in the
space's own state dir, not in `~/.claude`.

## Modes

| Mode | Claude Code | ACP harnesses: the owner answers |
| --- | --- | --- |
| `autopilot` | `auto`: Claude Code's safety check flags the risky calls | only the guarded commands (below) |
| `edits` | `acceptEdits` | commands; reads and edits go through |
| `supervised` | `default` | everything but reads and searches |
| `plan` | `plan` | everything but reads and searches |

On an ACP harness, codehead also sets the agent's own mode where it lists a match
(`session/set_mode`): `plan` → its plan / architect mode, `edits` → its accept-edits mode,
`supervised` → its default / ask mode. Autopilot keeps the agent's default mode: an own auto
mode would skip the permission requests the guard answers.

**Guard.** In autopilot, an ACP agent's command that is hard to take back waits for you:
recursive deletes outside the project, force pushes, hard resets, `sudo`, `curl | sh`,
publishing, dropped databases and the like.

Questions show up in the [thread view](/docs/concepts/thread-view/). codehead's own tools
(`send`, `agents`, `thread`, …) never ask.

## Sandbox

With `sandbox = "os"` (the default) and bubblewrap (Linux) or Seatbelt (macOS) on the machine,
every harness process runs in an OS sandbox, in every mode. The table shows the default access,
the template `read`. The template `private` also hides other repos and other threads' worktrees.
The template `open` lets agents write your home and your other repos; you pick it per thread or
as your default.

| | Agents may | Agents never |
| --- | --- | --- |
| Write | the thread's worktree and its other checkouts, their git dirs, temp, the harness's own state (`~/.claude`, `~/.codex`, …), tool caches (`~/.cache`, `~/.cargo`, `~/.npm`, …) | your home, the main checkout, other repos, `.git/config` and `.git/hooks`, programs in the caches (`~/.cargo/bin`, …) |
| Read | the rest of the file system | `~/.ssh`, `~/.aws`, `~/.config/gh`, `~/.gnupg`, `~/.kube`, `~/.netrc`, registry tokens, `.env*` outside the worktree |
| Network | every public host, through codehead's proxy (`network = "on"`) | localhost and private addresses, unless `network_allow` names them; with `network = "allow"`: every host `network_allow` does not name |

- **Credentials stay outside.** `git push`, `fetch`, `pull`, `ls-remote` and `gh pr`,
  `issue`, `run`, `api` (reads only) go from the sandbox to the thread's host, which runs them
  with your keys: only in a checkout of the thread, only to a configured remote, 0 hooks (on a
  thread of a [space](/docs/concepts/spaces/#github): only to its GitHub owners, with its login and key).
  Everything else of `gh` has 0 token in the sandbox.
- **Keychain logins reach the sandbox another way.** The sandbox hides `~/Library/Keychains`
  on macOS (1 file holds every item, the gh token too) and the D-Bus bus (Secret Service) on
  Linux. A harness with its login there gets it from codehead instead:

  | Harness | How | Your step |
  | --- | --- | --- |
  | Claude Code (macOS) | codehead runs `claude setup-token` and keeps the 1-year token in your keychain; `CLAUDE_CODE_OAUTH_TOKEN` at each sandboxed start | 1 browser sign-in at codehead's start, again after 330 days |
  | Hermes, OpenClaw (macOS) | Claude Code's token, as `CLAUDE_CODE_OAUTH_TOKEN` | none |
  | Cursor (macOS) | `AGENT_CLI_CREDENTIAL_STORE=file`: its login in `~/.cursor/auth.json`; codehead runs `cursor-agent login` with it | 1 browser sign-in at codehead's start |
  | goose | codehead reads goose's keyring item and passes each secret as its variable (`ANTHROPIC_API_KEY`, …) | none (macOS may ask once to allow `security`) |

  On macOS codehead reads and writes these keychain items through `/usr/bin/security`: its
  place on an item's access list holds across codehead builds, so macOS asks for 0 password
  per thread. An item an older codehead build wrote asks 1 last time, at its 1st read: codehead
  then writes it again with `security` on the list. Any program of your user can read the token the same way; agents in the
  sandbox cannot (`~/Library/Keychains` is hidden).

  The start step runs on the terminal before the 1st screen; ctrl+c skips it for 24 h.
  `codehead login-token <harness>` runs it any time. A variable already in codehead's
  environment wins; `login_env` under `[harness.<name>]` renames it. Harnesses with a login
  file in their state (Codex, OpenCode, pi, Devin, Claude Code on Linux, …) need none.
- **Native sandboxes stay on.** Codex runs with `workspace-write` (`read-only` in plan mode).
  Claude Code's own sandbox (`sandbox.enabled`, `failIfUnavailable`) runs inside codehead's on
  Linux when `socat` is installed. macOS refuses a sandbox inside Seatbelt: there, only
  codehead's.
- **The guard stays.** The guarded commands of ACP agents still wait for you.
- **The card says so.** `⛨ os` next to the agent's name on its card: sandboxed. `⚠ unsandboxed` in yellow:
  `sandbox = "off"`, or 0 bubblewrap / Seatbelt on the machine.

- **`.git/config` stays read only in the sandbox.** A key like `core.fsmonitor` or
  `core.sshCommand` would run its program at your next `git` call, outside the sandbox. So
  `git config` and `git remote` go to the host: reads and `user.*`, `branch.*`, `push.*`,
  `pull.*` run at once; every other change (`core.*`, `alias.*`, `remote add`, `set-url`, …)
  waits for your yes in the thread view. `--global`, `--system`, `--file` and `-e` never run.

- **The network goes through a proxy.** On Linux the sandbox has its own network namespace and
  reaches the outside only through codehead's proxy. Traffic that is not HTTP (ssh, a database
  port) and tools that ignore the proxy variables get no network. With `network = "on"` and
  `localhost`, `127.0.0.1` or `::1` in `network_allow` (a model gateway on your machine), the
  sandbox keeps your network instead, with no proxy in between. A dev server listens on the
  thread's ports (`$PORT`, `$CODEHEAD_PORT` to +9); codehead forwards those from your
  `127.0.0.1` into the sandbox.
- **The session's sockets are hidden.** `$XDG_RUNTIME_DIR` (D-Bus, systemd, ssh-agent, gpg-agent),
  the X11 and ICE sockets and the docker and podman sockets: a process could start programs
  outside the sandbox through them. Shell histories, browser profiles and X11 cookies are hidden
  with the key folders.
- **Your setup stays yours to change.** In a checkout the agent writes `.vscode`, `.claude`,
  `.cursor`, `.codex`, `.helix`, `.mcp.json`, `.envrc` and a tracked hooks dir (`.githooks`, `.husky`):
  the diff shows each change, the changes view ranks them critical, and the thread names each one
  that came or changed at the turn's end. Under your home (`open`): editor, IDE, terminal and
  window manager configs, the harnesses' skills, commands, agents and `CLAUDE.md`.
- **What runs as you with 0 diff to show it stays read only.** The `.git` file, `.git/config`
  and `.git/hooks`, an untracked hooks dir, `.codehead/` rules. Under your home: shell and login
  startup files, `~/.gitconfig`, `~/.local/bin`, mise, direnv, pip and uv configs, the harnesses'
  binaries and their hook, MCP and plugin configs. A startup file that links into the thread's
  checkout (a dotfiles repo) is written: the diff shows it.
- **Build caches get a throwaway layer (Linux).** With bubblewrap, `~/.cargo/registry/src`,
  `~/.cargo/git/checkouts`, `~/.local/share/mise/installs`, `~/.local/share/uv/tools`,
  `~/.local/share/uv/python` and `~/go/pkg/mod` are layered per agent session: the agent's writes
  there go away when the session ends, and your copy stays as it was. On macOS (Seatbelt) and in
  the container tier these folders are plainly writable.
- **A refusal shows once.** When the sandbox blocks a path, the thread shows
  `the sandbox blocked <path> · the thread's access: quick menu, w`, once per path.
- **Moved refs are named.** An agent writes the shared git dir, so it can move a branch or tag
  that is not its own. codehead compares the refs before and after each turn and names every
  other ref that moved, with the command that puts it back. It does not put it back by itself.
- **Scripts come from the base commit.** The teardown and resume scripts codehead runs as you come
  from the commit the worktree started on (without one: the main checkout's HEAD), never from
  the worktree's copy.

With [spaces](/docs/concepts/spaces/), a thread's sandbox also hides the other spaces: their
folders, their threads' worktrees, their records in codehead's data dir, their harness state
and Claude scratchpads, in every template. The access panel's row `other spaces` says
`hidden`. With 2+ spaces, an agent without a sandbox starts on a thread of a space only after
your `>sandbox` for that thread; see [Spaces → Sandbox off](/docs/concepts/spaces/#sandbox-off).

An agent that needs more: `sandbox_write` and `sandbox_deny` in the
[configuration](/docs/reference/configuration/), or `sandbox = "off"` in its file (only
that agent; its card shows `⚠ unsandboxed`). Keep such an agent for setup work.

## Avatars

Each agent gets an animated 7×4 braille avatar, shown in the thread view, in settings → agents
and in the menu. It acts out the agent's status: it talks and blinks with its eyes while it
works, looks around while it monitors, flashes when it waits on you.

4 families, 7 categories:

- **REGI** (`regi:<n>`, the default): a wireframe rock in 1-dot braille that floats (cube,
  slab, stele, capsule, gem, 4-point star, ellipse …), with eye dots in 1 of 12 patterns that
  talk and blink
- **GEO** (`geo:<n>`, `geob:<n>`): geometry: platonic solids, prisms, frames, knots, a
  tesseract, gems and crystals
- **BIO** (`bio:<n>`, `biob:<n>`): life: a DNA helix, viruses, neurons, mycelium, coral, a
  brain, cells that divide
- **SPACE** (`space:<n>`, `spaceb:<n>`): black holes, galaxies with star trails, planets,
  moons, craft, UFOs

GEO, BIO and SPACE are ray-marched, each shape with its own motion; **A** draws them solid,
**B** as outlines (only the silhouette and the folds). Blocked, every avatar turns yellow.

An id takes options: `regi:12 eyes=3 speed=0.5` (eye pattern, float speed), `geo:40 speed=2`.

On the agent form, `enter` on the avatar row opens the picker: `tab` switches the category,
`←→↑↓` picks, `s` previews a status, `f` sets the float speed, `e` the eye pattern (REGI),
`enter` takes it. When an agent appears in a thread, it spawns: it forms out of braille goo in
its color.

## Colors

An agent's color marks its avatar, its name and its messages. 23 pastels, picked to sit next to
the accent and the status hues of the [color scheme](/docs/reference/configuration/):

<p class="swatches">
<span style="--c:#b8a6ff">lavender</span> <span style="--c:#d6acf0">lilac</span>
<span style="--c:#98acf6">periwinkle</span> <span style="--c:#80beee">sky</span>
<span style="--c:#a0d0f0">glacier</span> <span style="--c:#b0dee6">ice</span>
<span style="--c:#7ed4ce">aqua</span> <span style="--c:#64bab0">teal</span>
<span style="--c:#a4e4c2">mint</span> <span style="--c:#76ca98">jade</span>
<span style="--c:#a2c494">sage</span> <span style="--c:#8ab870">fern</span>
<span style="--c:#b6ca7c">moss</span> <span style="--c:#cee492">lime</span>
<span style="--c:#e4ccaa">sand</span> <span style="--c:#f6b686">apricot</span>
<span style="--c:#faa690">peach</span> <span style="--c:#f48c86">coral</span>
<span style="--c:#ea789e">raspberry</span> <span style="--c:#f2a0bc">rose</span>
<span style="--c:#f8c2d2">blush</span> <span style="--c:#e696d6">orchid</span>
<span style="--c:#98a4be">slate</span>
</p>

0 yellow: yellow means an agent waits on you. On the agent form, `enter` on the color row
opens the color picker: every color as a swatch, the agent live in the color under the cursor
(`←→↑↓` pick, `enter` takes it, `esc` back). Old names still work: `red` → raspberry, `orange` → apricot, `green` →
sage, `blue` → glacier, `purple` → lavender, `gray` → slate. An unknown name: the accent.

## Output styles

An output style is a Markdown file (Claude Code format: frontmatter plus body) that sets how
an agent writes. codehead ships its styles in `output-styles/`; `styles` in the
[configuration](/docs/reference/configuration/) points at your own folder. A session gets its
agent's style, voice and instructions in its system prompt when it starts, so a changed style
file applies to the next session.

## Edits and live sessions

A session keeps the profile it started with. After an edit, codehead ends the agent's idle
sessions; the next message starts them again with the new profile and the conversation kept.
A changed harness or codex account starts fresh (a claude account keeps the conversation: its
sessions stay in `~/.claude`, or in its space's state dir). Agents mid-turn keep going on the old profile until
the turn ends.

## Picks and deletes

A new thread starts with 0 agents picked: pick 1 or more on the form (`-a` picks them from the
CLI); a start with 0 picks asks for an agent. Deleting an agent archives its file and takes it
off its threads: old threads still show its name in their history. A thread left with 0 agents
keeps its history until you add 1.
