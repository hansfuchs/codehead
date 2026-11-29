---
title: Installation
description: Install, update and remove codehead.
---

<!-- DRAFT 2026-11-28: copy by an agent, the owner rewrites it before a deploy -->

## Install script

```sh
curl -fsSL https://codehead.sh/install | sh
```

The script picks the release build for your system from
[GitHub releases](https://github.com/hansfuchs/codehead/releases), checks its sha256 (and its
build provenance, when `gh` is logged in) and puts `codehead` into `~/.local/bin`. That binary is
the only file it writes. No sudo. `CODEHEAD_INSTALL_DIR` sets another directory.

Then it prints which optional tools it found (gh, gitleaks, osv-scanner, hyperfine, yazi,
portless, rtk) and, for each missing one, what codehead does without it and where to get it.
On Linux it also checks that `bwrap` can start.

A given version:

```sh
curl -fsSL https://codehead.sh/install | sh -s -- 0.3.216
```

The optional tools too:

```sh
curl -fsSL https://codehead.sh/install | sh -s -- --with-extras
```

`--with-extras` runs `codehead tools install`: portless (`npm -g`), yazi, gitleaks, osv-scanner
and hyperfine (brew, else `go install` or cargo), each command printed before it runs. It asks
before each `rtk init`. These tools come unpinned: the newest version from brew, `npm -g`,
`go install …@latest` or cargo at the time you run it.
`--help` prints the usage.

The script never runs sudo and never changes the OS trust store. A tool that needs a system
package (git, bubblewrap, socat, a clipboard tool) gets its line printed: you run it.

## Tools

codehead calls other tools (git, gh, portless, yazi, …), it never bundles them. 1 list, in the
binary:

```sh
codehead tools                  # found / missing, what codehead does without each, 1 install line
codehead tools install          # the missing ones that need 0 root, each command printed first
codehead tools install yazi     # 1 tool
codehead tools trust            # portless trust: its local CA into the OS trust store
```

- `codehead setup` shows the missing tools on its own screen: pick the ones to install. It asks
  about `portless trust` there too. The answer starts at no: codehead never adds a CA to the
  trust store unasked.
- A missing tool later: a `system` notification (`ctrl+n`) says what is off and which command
  fixes it. `enter` copies the command, `x` marks it seen for good.
  `CODEHEAD_NO_TOOL_NOTES=1` turns these off.

## Updates

A release is built from each push to `main` that changes the app and passes CI. codehead looks for a newer release once a
day in the background and prints 1 line when it quits. To update:

```sh
codehead --update
```

`CODEHEAD_NO_UPDATE_CHECK=1` turns the check off.

## From source

```sh
git clone https://github.com/hansfuchs/codehead
cd codehead
just install   # or: cargo install --locked --path .
```

## Uninstall

Stop running threads first (`codehead ctl <thread> '{"op":"stop"}'`, or let them idle out),
then remove the binary and, if you like, its data:

```sh
rm ~/.local/bin/codehead
rm -rf ~/.local/share/codehead ~/.config/codehead ~/.cache/codehead ~/.config/codehead.toml
```
