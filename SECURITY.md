# Security

## Report a vulnerability

Report it privately: [open a security advisory](https://github.com/hansfuchs/codehead/security/advisories/new).
Please do not open a public issue for it.

Say what an attacker can do, the steps to reproduce it, `codehead --version` and your OS. Leave out real
tokens and keys. 1 person maintains codehead, so there is no guaranteed response time.

## Supported versions

Only the [latest release](https://github.com/hansfuchs/codehead/releases/latest) gets fixes. Update with
`codehead --update`.

## What the sandbox does

By default each agent runs in an OS sandbox: bubblewrap on Linux, Seatbelt on macOS. Your checks, commit
hooks and worktree setup scripts run in one too. With the default settings an agent:

- writes only its thread's checkouts and their git dirs, temp folders, tool caches and its harness's own state
- cannot read a fixed list of secrets, such as `~/.ssh`, `~/.aws`, `~/.config/gh`, keychains and browser profiles
- cannot change `.git/config` or `.git/hooks`
- reaches the network through codehead's proxy, which blocks localhost and private addresses

The full rules: [Agents → Sandbox](https://codehead.sh/docs/concepts/agents/#sandbox).

## What it does not do

- **It does not stop data leaks.** An agent reads most of your disk and reaches every public host. A secret
  outside the hidden paths can leave your machine. `sandbox_access = "private"` hides your other repos,
  `sandbox_deny` hides more paths, `network = "allow"` limits the hosts.
- **It does not hide the harness's own login** where that is a file, nor secrets inside the checkout.
- **It is not always on.** Without bubblewrap or Seatbelt, or with `sandbox = "off"`, agents run with your full
  rights. Their card then says `⚠ unsandboxed`.
- **It does not keep agents from your remotes.** `git push` and some `gh` commands run outside the sandbox with
  your login, limited to the thread's checkouts and their configured remotes.
- **It does not make the code safe.** What an agent wrote runs with your rights once you run it yourself.
  Read the diff first.
- **On macOS, build caches are plainly writable.** On Linux, installed packages and toolchains in them get a
  throwaway layer per session.
- **It is no virtual machine.** A hole in the kernel, bubblewrap or Seatbelt can break it.

No outside Rust developer has reviewed the sandbox yet.

A way around a rule in the first list is a vulnerability: please report it. The limits in the second list are known.
