<!-- DRAFT 2026-11-28: copy by an agent, the owner rewrites it before a push -->
# codehead

<p>
  <a href="https://github.com/hansfuchs/codehead/releases/latest"><img alt="Latest release" src="https://img.shields.io/github/v/release/hansfuchs/codehead?color=cc5c10"></a>
  <img alt="Linux and macOS" src="https://img.shields.io/badge/platform-Linux%20%7C%20macOS-150700">
  <a href="LICENSE"><img alt="License: Apache-2.0" src="https://img.shields.io/badge/license-Apache--2.0-e3d2be"></a>
</p>

**Keep your head in the code.**

A terminal UI for coding agents, for Linux and macOS. codehead runs the agents in your terminal,
runs your tests, linters and benchmarks against what they wrote, and sorts the diff so you read
the risky part first. Agents run in an OS sandbox by default.

It starts the agent CLI you already use and its login. Claude Code is the harness codehead is
built with every day. Codex is wired over its own `codex app-server`; OpenCode, Goose, Cursor,
Pi, Oh My Pi, Devin, Grok Build, Kimi Code, Amp, Hermes Agent and OpenClaw over the Agent Client
Protocol. None of these 12 is tested end to end yet.

[Website](https://codehead.sh) · [Docs](https://codehead.sh/docs/) ·
[Quick start](https://codehead.sh/docs/quick-start/)

## Install

```sh
curl -fsSL https://codehead.sh/install | sh
```

The script puts 1 binary into `~/.local/bin` and prints which optional tools it found.
Needs git and 1 harness on `PATH`, logged in
([the list](https://codehead.sh/docs/requirements/)). Update with `codehead --update`.
A release is built from each push to `main` that changes the app and passes CI.

## How it works

- `codehead`: the screens (task form, threads, agents, settings, thread view).
- `codehead host <thread>`: 1 detached process per thread. It runs 1 harness session per
  agent (Claude Code: `claude -p`, stream-json; Codex: `codex app-server`; the others: Agent Client
  Protocol) and keeps
  going when the terminal closes.
- `codehead mcp`: the MCP server every agent gets: `send`, `agents`, `thread`, and more tool
  groups when the thread uses them (`projects`, `review`, `flow`, `stash`, …).
- Records: `~/.local/share/codehead/threads/<id>/{thread.json,events.jsonl}`, agents in
  `~/.config/codehead/agents/<name>.toml`.

See [threads](https://codehead.sh/docs/concepts/threads/) for the details.

## Development

```sh
just check     # clippy (warnings fail) + tests, like CI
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
