# codehead

<p>
  <a href="https://github.com/hansfuchs/codehead/releases/latest"><img alt="Latest release" src="https://img.shields.io/github/v/release/hansfuchs/codehead?color=cc5c10"></a>
  <img alt="Linux and macOS" src="https://img.shields.io/badge/platform-Linux%20%7C%20macOS-150700">
  <a href="LICENSE"><img alt="License: Apache-2.0" src="https://img.shields.io/badge/license-Apache--2.0-e3d2be"></a>
</p>

**Keep your head in the code.** Your editor and your coding agents, in 1 terminal.

<p align="center">
  <img alt="codehead: a line comment on a migration goes to the agent, its fix turns the tests red, the ship gate holds, the agent fixes the cause, the tests pass" src="site/public/demo/readme.gif" width="960">
</p>

codehead is the terminal workspace for coding with agents or handing them whole
tasks, so you move at their speed and still know your codebase.

It runs the agent CLI you already use, with the login you already have. It runs your
tests, linters and type checker after each agent turn that changed files, sorts the diff so you read the risky
part first, and sends your line comments back to the agent. Every agent runs in an OS sandbox by default.

- **Hand off a part**: select it in Helix or Neovim, `alt+m` `c`, keep writing.
- **Run it yourself**: `ctrl+t` opens your shell beside the editor, in the checkout you are working on.
- **Jump between worktrees**: `alt+t` finds the thread, `alt+2` shows its diff, `e` opens the line.
- **1 task, 1 thread**: named agents, every message, tool call and question visible and steerable.
- **Machines read first**: your checks run on each turn that changed files. Red, stale or unread → the ship gate asks.
- **Read in order of risk**: schema and API first, then logic, config, UI, docs, tests. Generated files fold.
- **Comments on the line**: `c` on a selection, `ctrl+enter` sends them; the agent resolves each one with a note.
- **Edit the line yourself**: `e` on a line of the diff opens it in Helix or Neovim, inside the thread. The agent hears what you changed before its next turn.

[Website](https://codehead.sh) · [Docs](https://codehead.sh/docs/) ·
[Quick start](https://codehead.sh/docs/quick-start/) ·
[Why I built it](https://hansfuchs.dev/blog/who-reads-the-diff)

## Install

```sh
curl -fsSL https://codehead.sh/install | sh
```

Then `codehead setup`: the wizard checks the tools, the logins and the first agent.

The script puts 1 binary into `~/.local/bin` and prints which optional tools it found.
Needs git and 1 harness on `PATH`, logged in
([the list](https://codehead.sh/docs/requirements/)). Update with `codehead --update`.
Fish completions: copy `completions/codehead.fish` into `~/.config/fish/completions/`.
A release is built from each push to `main` that changes the app and passes CI.

Harnesses: Claude Code (stream-json) is the one codehead is built with every day. Codex over
`codex app-server`; OpenCode, Goose, Cursor, Pi, Oh My Pi, Devin, Grok Build, Kimi Code, Amp,
Hermes Agent, OpenClaw, Gemini CLI, Copilot CLI, Kiro, Droid, Mistral Vibe and Muse Code over
the Agent Client Protocol. These 18 are wired, not yet tested end to end.

**What it is not**: no agent fleet, no cloud, no account. 0 telemetry, nothing to sell,
Apache-2.0.

## How it works

- `codehead`: the screens (task form, threads, agents, settings, thread view).
- `codehead host <thread>`: 1 detached process per thread. It runs 1 harness session per
  agent (Claude Code: `claude -p`, stream-json; Codex: `codex app-server`; the others: Agent Client
  Protocol) and keeps
  going when the terminal closes.
- `codehead mcp`: the MCP server every agent gets: `send`, `agents`, `thread`, `review`,
  `sequence`, `stash`, ….
- Records: `~/.local/share/codehead/threads/<id>/{thread.json,events.jsonl}`, agents in
  `~/.config/codehead/agents/<name>.toml`.

See [threads](https://codehead.sh/docs/concepts/threads/) for the details.

## Development

```sh
just check     # rustfmt, clippy (warnings fail), tests, tidy, like CI
just hooks     # git hooks: the same checks before each push
just install   # release build, linked into ~/.local/bin
just site      # website dev server (site/, Astro)
just lab       # ASCII lab: avatars, experiments (lab/, own crate, 0 CI)
```

- Rust toolchain: pinned in `rust-toolchain.toml`.
- Releases: `.github/workflows/release.yml` with `scripts/`. Version = `major.minor` of
  `Cargo.toml` + the commit count on `main`.
- Website: `site/`, deployed to Vercel (root directory `site`). The install script is
  `site/public/install.sh`, served at `https://codehead.sh/install`.

## Maintainer

Hans Fuchs. Agents wrote the code, most of it inside codehead itself; what holds the standard is in `CLAUDE.md`,
`tests/tidy` and `.github/workflows/ci.yml`.

## License

[Apache-2.0](LICENSE).
