---
title: Agents
description: Named agents with a model, a mode, a style and a face.
---

An agent is a name, a [harness](/docs/requirements/#a-harness) and a profile, kept in 1 TOML
file: `~/.config/codehead/agents/<name>.toml`. The **agents** tab edits the same file; its
harness field takes `harness` or `harness/model` (`claude/opus`, `codex/gpt-5.5`, `opencode`).

```toml
harness = "claude"        # claude · codex · opencode · goose · cursor · pi · omp · devin · grok · kimi · amp · hermes · openclaw
model = "opus"            # an alias or a full model id; unset: Claude Code's default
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

Agents never see your SSH keys. Every harness process runs in an OS sandbox, in every mode
(setting `sandbox = "os"`, the default): bubblewrap on Linux, Seatbelt on macOS.

| | Agents may | Agents never |
| --- | --- | --- |
| Write | the thread's worktree and its other checkouts, their git dirs, temp, the harness's own state (`~/.claude`, `~/.codex`, …), tool caches (`~/.cache`, `~/.cargo`, `~/.npm`, …) | your home, the main checkout, other repos, `.git/config` and `.git/hooks`, programs in the caches (`~/.cargo/bin`, …) |
| Read | the rest of the file system | `~/.ssh`, `~/.aws`, `~/.config/gh`, `~/.gnupg`, `~/.kube`, `~/.netrc`, registry tokens, other repos and other threads' worktrees, `.env*` outside the worktree |
| Network | every host (`network = "on"`) | with `network = "allow"`: other hosts than `network_allow` |

- **Credentials stay outside.** `git push`, `fetch`, `pull`, `ls-remote` and `gh pr`,
  `issue`, `run`, `api` (reads only) go from the sandbox to the thread's host, which runs them
  with your keys: only in a checkout of the thread, only to a configured remote, 0 hooks.
  Everything else of `gh` has 0 token in the sandbox.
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

An agent that needs more: `sandbox_write` and `sandbox_deny` in the
[configuration](/docs/reference/configuration/), or `sandbox = "off"` in its file (only
that agent; its card shows `⚠ unsandboxed`). Keep such an agent for setup work.

## Avatars

Each agent gets an animated 7×4 braille avatar, shown in the thread view, on the agents tab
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
A changed harness starts fresh. Agents mid-turn keep going on the old profile until the turn
ends.

## Default agent

The default agent is preselected for new threads and leads threads of deleted agents: the
`agent` config key, else an agent named `amon`, else the first agent by name. Deleting an
agent archives its file: old threads still show its name.
