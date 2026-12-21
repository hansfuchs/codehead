---
title: CLI
description: codehead's command line.
---

```text
codehead
codehead [-a agent[,agent…]] [-b branch] [-c] [-n] [title...]
codehead --view <thread>
codehead --cost <thread>
codehead --tokens <thread>
codehead ctl <thread> '<json>'
codehead setup [--dry]
codehead side-jobs [--check]
codehead density [--check] [path…]
codehead comments [--strict] [--since <rev>] [path…]
codehead account [list | add <claude|codex> <name> | remove <claude|codex> <name>]
codehead space [list | add <id> | folder <id> <path>]
codehead --version
codehead --update
```

| Option | Effect |
| --- | --- |
| (0 options) | the thread you opened last, from any dir (archived threads and sub-threads: never); `esc esc`: the start screen. 0 such thread: the start screen on its code tab; 0 threads yet, or 0 editor (setting `code_editor`): on the new-thread form |
| `-a agent[,agent…]` | agents preselected for the new thread (default: 0: the form asks for 1) |
| `-b branch` | branch for a new worktree (default: `<prefix>/<title slug>`) |
| `-c` | copy the picked note paths to the clipboard, start nothing |
| `-n` | dry run: print what would start, start nothing |
| `title...` | prefills the title |
| `--view <thread>` | the thread view of a thread (its id, or a prefix: the newest match) |
| `--cost <thread>` | the cost box of a thread, full screen |
| `--tokens <thread>` | the token report of a thread, see [threads](/docs/concepts/threads/#token-report) |
| `ctl <thread> '<json>'` | 1 command to a thread's host, see [threads](/docs/concepts/threads/#scripting) |
| `setup [--dry]` | the setup wizard, full screen: harnesses, home repo, crew, a tutorial in a sandbox (scripted agents, 0 tokens; your threads, agents and settings stay untouched), next steps. `--dry`: every screen, 0 writes |
| `side-jobs [--check]` | who runs each [side job](/docs/concepts/models/#side-jobs); `--check`: 1 small call per job in the current dir, exit 1 on a fail |
| `density [--check] [path…]` | the [density check](/docs/dx/code-quality/#density) on whole files: git's files below the paths (default: the current dir), every line counts. Fixes the blank lines; `--check`: lists them, exit 1 on a find |
| `comments [--strict] [--since <rev>] [path…]` | the [one-line comments check](/docs/dx/code-quality/#one-line-comments): `path:line: size` per long comment, writes 0 bytes. Whole files of git below the paths, every line counts; `--since <rev>`: the lines added since that commit, untracked files whole. `--strict`: exit 1 on a find |
| `account [list \| add … \| remove …]` | the [subscription accounts](/docs/concepts/agents/#subscription-accounts): `list` (each with its login and agents); `add <claude\|codex> <name>`: a browser sign-in (claude: piped stdin: a token of `claude setup-token`); `remove`: its login and dir gone. The agent form runs `add` on its own after a save |
| `space [list \| add … \| folder …]` | the [spaces](/docs/concepts/spaces/): `list` (0 words too): 1 line per space with its folders, GitHub owners, subscriptions; `add <id>`: a new `spaces/<id>.toml`; `folder <id> <path>`: an existing folder into the space's `roots`. A missing spaces dir gets the shipped `personal` and `work` first |
| `linear-key` | read a Linear API key from stdin into the keychain, see [issue trackers](/docs/guides/issue-trackers/) |
| `login-token <harness> [--remove]` | the sign-in of a harness whose login the sandbox hides (`claude`: `claude setup-token`, the token into the keychain; `cursor`: a sign-in into its file); piped stdin: the token from it; `--remove`: the stored token gone. codehead's start runs it on its own when due, see [Agents → Sandbox](/docs/concepts/agents/#sandbox) |
| `-V`, `--version` | print the version |
| `--update` | install the latest release with the install script |
| `help`, `-h`, `--help` | the commands; `help <command>` or `<command> --help`: 1 command; `help all`: everything, with every key |

`codehead host <thread>` and `codehead mcp` are codehead's own processes (the thread host, the
agents' MCP server). codehead starts them; you do not need to.

## Environment

| Variable | Effect |
| --- | --- |
| `CODEHEAD_CONFIG` | config file path (default `~/.config/codehead.toml`) |
| `CODEHEAD_NOTES`, `CODEHEAD_STYLES`, `CODEHEAD_PREFIX`, `CODEHEAD_MODELS`, `CODEHEAD_MESSAGES`, `CODEHEAD_THOUGHTS`, `CODEHEAD_SCHEME`, `CODEHEAD_MOTION`, `CODEHEAD_SIDEBAR_KEY`, `CODEHEAD_QUICK_KEY`, `CODEHEAD_COMMAND_KEY`, … | override the [config keys](/docs/reference/configuration/): each with its variable there. Old name of the sidebar key, still read: `CODEHEAD_MENU_KEY` |
| `CODEHEAD_HOME` | data folder (default `~/.local/share/codehead`) |
| `CODEHEAD_RUN` | socket folder (default `$XDG_RUNTIME_DIR/codehead`) |
| `CODEHEAD_ACP_<NAME>` | the ACP command of harness NAME (`CODEHEAD_ACP_PI="npx pi-acp"`) |
| `CODEHEAD_VSCODE` | VS Code binary for the IDE (`e`, menu → IDE) |
| `CODEHEAD_DRAFTS` | drafts folder (default `~/.cache/codehead/drafts`) |
| `CODEHEAD_NO_UPDATE_CHECK` | `1`: no daily release check |
| `CODEHEAD_KEYLOG` | `1`: log every key event to `~/.cache/codehead/keys.log` (what the terminal sends) |
| `CODEHEAD_INSTALL_DIR` | install script target (default `~/.local/bin`) |
| `CODEHEAD_THREAD`, `CODEHEAD_AGENT` | codehead sets them for each agent session: the thread id and the agent's name |
| `CLAUDE_CODE_ARTIFACT` | codehead sets `1` for its sessions unless set (Artifact tools on) |
