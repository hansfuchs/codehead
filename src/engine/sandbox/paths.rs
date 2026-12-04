//! The paths each rule of a sandbox policy covers (`policy::build`): under $HOME,
//! in a checkout, and the harnesses' own hosts.

use std::path::{Path, PathBuf};

/// Stores under $HOME that builds and installs write, and that hold 0 program the owner runs
/// later (content-addressed, checked on use): never a tool's whole dir, whose `bin` sits on
/// PATH (`~/.local/share/pnpm/pnpm`, `~/.bun/bin`). A missing path gets 0 bind: the dirs the
/// tools make are made first (`home::ensure_caches`).
pub(super) const CACHES: [&str; 10] = [
    ".cargo/registry",
    ".cargo/git",
    ".cargo/.package-cache",
    ".cargo/.package-cache-mutate",
    ".cargo/.global-cache",
    ".npm",
    ".pnpm-store",
    ".local/share/pnpm/store",
    ".yarn/berry/cache",
    "go/pkg",
];

/// Inside the harnesses' state (written by them): their programs and the configs that name
/// programs (hooks, MCP servers, plugins). Read only: the owner's next plain `claude` or `codex`
/// runs them outside any sandbox.
pub(crate) const HARNESS_PROGRAMS: [&str; 45] = [
    ".local/share/claude/versions",
    ".claude/settings.json",
    ".claude/settings.local.json",
    ".claude/hooks",
    ".claude/plugins",
    ".claude/commands",
    ".claude/agents",
    ".claude/skills",
    ".claude/local",
    ".claude/jobs",
    ".claude/routines",
    ".claude/workflows",
    ".claude/rules",
    ".claude/output-styles",
    ".claude/dev-mods",
    ".claude/cowork_plugins",
    ".claude/scheduled_tasks.json",
    ".claude/launch.json",
    ".claude/daemon.json",
    ".claude/CLAUDE.md",
    ".codex/config.toml",
    ".codex/rules",
    ".codex/AGENTS.md",
    ".config/opencode/opencode.json",
    ".config/opencode/opencode.jsonc",
    ".config/opencode/plugin",
    ".config/opencode/plugins",
    ".config/opencode/tool",
    ".config/opencode/agent",
    ".config/opencode/command",
    ".config/goose/config.yaml",
    ".config/amp/settings.json",
    ".cursor/mcp.json",
    ".cursor/hooks.json",
    ".cursor/extensions",
    ".pi/agent/extensions",
    ".kimi/config.toml",
    ".kimi/mcp.json",
    ".pi/agent/settings.json",
    ".omp/agent/settings.json",
    ".omp/agent/extensions",
    ".hermes/config.yaml",
    ".hermes/hermes-agent",
    ".openclaw/openclaw.json",
    ".openclaw/extensions",
];

/// The harnesses' logins: hidden, but the running harness's own (in its state dirs): a Codex
/// agent never reads the Claude account's token.
pub(super) const HARNESS_CREDENTIALS: [&str; 6] = [
    ".claude/.credentials.json",
    // its MCP servers' env holds API keys
    ".claude.json",
    ".codex/auth.json",
    ".local/share/opencode/auth.json",
    ".config/goose/secrets.yaml",
    ".local/share/amp/secrets.json",
];

/// What the owner's next build or run executes (crates' `build.rs`, plugin jars, tool installs,
/// pre-commit hook repos): the agent's writes stay in a layer of its sandbox
/// (`Policy::layered`), the owner's copy stays as it was.
pub(super) const BUILT_LATER: [&str; 22] = [
    ".cargo/registry/src",
    ".cargo/registry/cache",
    ".cargo/git/checkouts",
    // a git db's config (`core.sshCommand` with `git-fetch-with-cli`), npm's cache index (a
    // packument and tarball the owner's next `npx` trusts)
    ".cargo/git/db",
    ".npm/_cacache",
    ".npm/_npx",
    "go/pkg/mod",
    // test browsers, uvx and dlx installs, go build objects, fish's generated completions
    ".cache",
    // mise's trusted configs, the nix profile on PATH
    ".local/state",
    ".local/share/mise",
    ".local/share/uv",
    ".bun",
    ".deno",
    ".gradle",
    ".m2",
    ".nuget",
    ".pub-cache",
    ".yarn/berry/global",
    // sst's pulumi and providers (`os.UserConfigDir()` of macOS, Linux)
    "Library/Application Support/sst",
    ".config/sst",
    // Claude Code writes them, the owner's running Claude sources them before each command
    ".claude/shell-snapshots",
    ".claude/session-env",
];

/// Programs and configs inside the caches: read only (an agent that swaps `~/.cargo/bin/cargo`
/// runs as the owner the next time).
pub(crate) const PROGRAMS: [&str; 12] = [
    ".cargo/bin",
    ".cargo/env",
    ".cargo/config.toml",
    ".cargo/config",
    ".bun/bin",
    "go/bin",
    ".local/share/pnpm/global",
    ".local/share/mise/shims",
    ".local/share/nvm",
    ".nvm",
    ".opencode/bin",
    ".hf-cli",
];

/// Files under $HOME that run as the owner later (shells, logins, git): read only with
/// `open` (an agent that writes `~/.bashrc` runs at the owner's next shell).
pub(crate) const AUTOSTART: [&str; 43] = [
    ".bashrc",
    ".bash_profile",
    ".bash_login",
    ".profile",
    ".zshrc",
    ".zshenv",
    ".zprofile",
    ".zlogin",
    ".config/fish",
    ".config/autostart",
    ".config/systemd",
    ".config/environment.d",
    ".gitconfig",
    ".config/git",
    // programs the owner runs by name (`just install` links codehead here), editor and
    // terminal startup files, desktop launchers
    ".local/bin",
    "bin",
    ".config/nvim",
    ".vimrc",
    ".tmux.conf",
    ".local/share/applications",
    ".ipython",
    ".local/share/nvim",
    ".xprofile",
    ".config/hypr",
    ".config/sway",
    ".config/i3",
    // Python's user site: a `sitecustomize.py` there runs in each `python` of the owner
    ".local/lib",
    // fish's vendor functions and completions: a `git.fish` there wraps every `git`
    ".local/share/fish",
    // terminals and prompts: their config names the shell or the commands they run
    ".config/ghostty",
    ".config/kitty",
    ".config/alacritty",
    ".config/wezterm",
    ".wezterm.lua",
    ".config/starship.toml",
    // tools that run what their config names: mise tasks and hooks, direnv's direnvrc, pip
    // and uv indexes, editors
    ".config/mise",
    ".config/direnv",
    ".config/uv",
    ".config/pip",
    ".config/zed",
    ".config/Code/User",
    ".config/helix",
    ".emacs.d",
    ".emacs",
];

/// codehead's files in a checkout that judge the agent's work: read only for it.
pub(super) const JUDGED: [&str; 4] = ["checks.toml", "bench.toml", "flows", "steps"];

/// What in a checkout runs as the owner later, outside the sandbox: the harnesses' project hooks,
/// plugins and MCP servers there, direnv on `cd`, editor tasks. Read only, whole dirs (a
/// renamed dir would leave its read-only files behind).
const RUNS_LATER: [&str; 16] = [
    ".claude",
    ".mcp.json",
    ".envrc",
    ".vscode",
    ".codex",
    ".opencode",
    "opencode.json",
    "opencode.jsonc",
    ".cursor",
    ".pi",
    ".kimi",
    ".goose",
    ".amp",
    ".omp",
    ".devin",
    ".grok",
];

/// `RUNS_LATER` in DIR. In HOME a harness's state dir is 1 of them (`.claude`, `.codex`): a
/// read-only one leaves the harness 0 transcript to resume or compact. `HARNESS_PROGRAMS`
/// keeps its programs there read only.
pub(crate) fn runs_later(dir: &Path, home: &Path) -> Vec<PathBuf> {
    let in_home = is_home(dir, home);

    RUNS_LATER
        .iter()
        .filter(|name| !in_home || !holds_harness_programs(name))
        .map(|name| dir.join(name))
        .collect()
}

/// DIR is HOME itself (a symlinked spelling too).
pub(super) fn is_home(dir: &Path, home: &Path) -> bool {
    dir == home || matches!((dir.canonicalize(), home.canonicalize()), (Ok(real), Ok(own)) if real == own)
}

/// NAME (under $HOME) holds 1 of `HARNESS_PROGRAMS`.
fn holds_harness_programs(name: &str) -> bool {
    HARNESS_PROGRAMS
        .iter()
        .any(|program| program.strip_prefix(name).is_some_and(|rest| rest.starts_with('/')))
}

/// The harnesses' own API hosts: `network = "allow"` lets them through always.
pub(super) const HARNESS_HOSTS: [&str; 18] = [
    ".anthropic.com",
    ".claude.ai",
    ".claude.com",
    ".openai.com",
    ".chatgpt.com",
    ".opencode.ai",
    ".cursor.com",
    ".cursor.sh",
    ".x.ai",
    ".moonshot.ai",
    ".moonshot.cn",
    ".kimi.com",
    ".ampcode.com",
    ".sourcegraph.com",
    ".devin.ai",
    ".openrouter.ai",
    ".nousresearch.com",
    ".googleapis.com",
];
