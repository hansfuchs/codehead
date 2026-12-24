# Provider scripts: `sandbox = "provider:<name>"`

codehead holds 0 provider account. A remote thread's box comes from your own script:

```sh
cp docs/providers/daytona ~/.config/codehead/providers/daytona
chmod +x ~/.config/codehead/providers/daytona
codehead   # settings → sandbox: provider:daytona
```

## Contract (same as Amp's self-hosted orbs)

codehead runs `~/.config/codehead/providers/<name>` with these env vars:

| Var | Value |
| --- | --- |
| `OP` | `spawn`, `pause`, `delete`, `snapshot` |
| `THREAD_ID` | the codehead thread |
| `IMAGE` | the image to boot: `.devcontainer/` `image`, else the `container_image` setting |
| `SNAPSHOT` | `spawn`: the setup snapshot to boot from (empty: none). `snapshot`: the key to save the box's state as |

- `spawn`: boot (or wake) the thread's box. The last stdout line: its SSH target, `user@host`,
  `user@host:port`, or `{"target": "user@host", "options": ["ProxyCommand=…"]}` for a box behind a
  gateway. Max. 10 min.
- `pause`: the thread's host ended (idle 15 min). Stop billing, keep the disk: the next
  `spawn` boots from it.
- `delete`: the thread was deleted. Remove the box.
- `snapshot`: the setup (`.codehead/setup`) ran well on the box. Keep its state under
  `$SNAPSHOT`; the next `spawn` on the same base commit gets it. 0 snapshots:
  exit 0, and `spawn` ignores `$SNAPSHOT` (codehead passes the key after each exit 0).
- Exit code != 0: codehead shows stderr in the host log (`~/.local/share/codehead/logs`).

## What the box needs

- sshd, reachable with your SSH key (codehead uses your ssh agent and config, `BatchMode=yes`).
- `git` and the same codehead version as this machine on `PATH` (`~/.local/bin` counts).
- the harnesses (`claude`, `codex` …) and their logins. API keys: in the box's env.
- 0 forge token: codehead pushes, fetches and calls `gh` on your machine.

## Examples

All examples are untested starting points: check each CLI's current flags first.

| Script | Provider | SSH |
| --- | --- | --- |
| `daytona` | Daytona | Daytona's SSH gateway (token user) |
| `e2b` | E2B | sshd in the sandbox, reached through a websocket proxy |
| `modal` | Modal | sshd in the sandbox, a Modal TCP tunnel |
| `vercel-sandbox` | Vercel Sandbox | sshd in the sandbox, a websocket proxy on an exposed port |
| `fly-sprites` | Fly Sprites | `sprite` CLI proxy as `ProxyCommand` |
| `docker-ssh` | a local Docker container | sshd in the container, a mapped port (test the contract with it) |
