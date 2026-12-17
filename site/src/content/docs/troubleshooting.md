---
title: Troubleshooting
description: What you see, why, and the command that fixes it.
---

## A harness shows as missing

codehead looks for the CLI on your `PATH`. Settings (`F4`) → **harnesses** names the command it looks for.

```sh
command -v claude
codehead tools
```

Installed under another name or path: set the command, for example for Pi.

```sh
export CODEHEAD_ACP_PI="npx pi-acp"
```

## An agent starts and stops at once

Its CLI is most often not logged in. Run the CLI by itself once (`claude`, `codex`), log in, then send the
message again. The host's log has the error:

```sh
ls -t ~/.local/share/codehead/logs/ | head -3
```

## The card says ⚠ unsandboxed

The agent runs, but without the [sandbox](/docs/concepts/agents/#sandbox). On Linux, `bwrap` is missing
or cannot start. Test it:

```sh
bwrap --ro-bind / / --unshare-user true && echo ok
```

- **`command not found`**: install `bubblewrap` with your package manager.
- **An error about a namespace or permissions**: your system blocks unprivileged user namespaces. Your distribution's docs
  say how to allow them for `bwrap`.

`sandbox = "off"` in the agent's file also shows this card.

## An agent cannot write a file or reach a host

The sandbox blocked it, and the thread names the path. Give this thread more access: quick menu
(`alt+m`), then `w`. For every thread, in `~/.config/codehead.toml`:

```toml
sandbox_write = "~/shared-cache"
network_allow = "localhost, db.internal"
```

A database port or SSH does not go through the sandbox's proxy on Linux, see
[the network](/docs/concepts/agents/#sandbox).

## The checks do not run

The ledger row is missing, or the ship gate says `checks not confirmed`. codehead runs only commands
that are confirmed in `.codehead/checks.toml`. Ask the agent:

```text
Find the test, lint, type and format commands of this repo, run each once, then confirm them for codehead.
```

`–` next to `secrets` or `deps`: the scanner is not installed. `codehead tools install` gets it.

## The setup script failed

Open the `setup` row at the top of the chat: it has the output. Common causes:

- codehead runs the script with `sh`. `[[` and arrays need `bash` or `zsh`.
- It runs in the sandbox: a write outside the worktree and the caches is blocked.
- It ran longer than 20 minutes.

Fix `.codehead/setup`, commit it, and tell the agent to run it again.

## A key does nothing

Your terminal, or a multiplexer around it, takes the key first. See what arrives:

```sh
CODEHEAD_KEYLOG=1 codehead
```

Press the key, quit, then read `~/.cache/codehead/keys.log`.

- **`ctrl+enter` or `ctrl+.`** needs a terminal with the kitty keyboard protocol (kitty, Ghostty, WezTerm,
  foot). Without it: `alt+enter` sends, `shift+F10` opens the menu.
- **`F1` to `F5`** taken by your desktop: `alt+1` to `alt+5` do the same.

## Images do not show in the files view

Previews are off inside tmux, zellij and screen. Start codehead in a terminal window of its own. The
setting `previews` picks the method.

## I closed codehead. Is my thread still running?

Yes. Each thread has its own host process. It ends 15 minutes after the last turn. `codehead` shows the
thread again. To stop the hosts of all threads now:

```sh
codehead --kill-hosts
```

Only 1 thread: `codehead ctl <thread> '{"op":"stop"}'`.

## Getting help

Open an issue on [GitHub](https://github.com/hansfuchs/codehead/issues) with:

- `codehead --version`, your OS and your terminal
- what you did, what you expected, what happened
- the last lines of the newest file in `~/.local/share/codehead/logs/`; read them first, they can hold
  paths and names of your project
