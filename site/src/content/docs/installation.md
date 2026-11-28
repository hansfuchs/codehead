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

`--with-extras` installs portless (`npm -g`), yazi, gitleaks, osv-scanner and hyperfine (brew,
else `go install` or cargo) and prints each step before it runs. It asks before `portless trust`
(a local CA in the OS trust store, may ask for your password) and before each `rtk init`.
These tools come unpinned: the newest version from brew, `npm -g`, `go install …@latest` or
cargo at the time you run it.
`--help` prints the usage.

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
