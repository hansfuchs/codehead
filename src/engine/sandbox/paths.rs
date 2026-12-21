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
/// runs them outside any sandbox. Prompt files (skills, commands, agents, rules, `CLAUDE.md`)
/// are the owner's setup: an agent writes them.
pub(crate) const HARNESS_PROGRAMS: [&str; 36] = [
    ".local/share/claude/versions",
    ".claude/settings.json",
    ".claude/settings.local.json",
    ".claude/hooks",
    ".claude/plugins",
    ".claude/local",
    ".claude/jobs",
    ".claude/routines",
    ".claude/workflows",
    ".claude/dev-mods",
    ".claude/cowork_plugins",
    ".claude/scheduled_tasks.json",
    ".claude/launch.json",
    ".claude/daemon.json",
    ".codex/config.toml",
    ".codex/rules",
    ".config/opencode/opencode.json",
    ".config/opencode/opencode.jsonc",
    ".config/opencode/plugin",
    ".config/opencode/plugins",
    ".config/opencode/tool",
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
pub(super) const BUILT_LATER: [&str; 23] = [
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
    // Playwright's test browsers on macOS (`~/.cache/ms-playwright` elsewhere)
    "Library/Caches/ms-playwright",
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

/// Files under $HOME that run as the owner later with 0 step of the owner's own (shells,
/// logins, git, PATH): read only with `open` (an agent that writes `~/.bashrc` runs at the
/// owner's next shell). Editor, IDE, terminal and window manager configs are the owner's setup:
/// an agent writes them. 1 that resolves into a checkout of the thread (a dotfiles repo) too:
/// the diff shows it.
pub(crate) const AUTOSTART: [&str; 24] = [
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
    ".xprofile",
    ".gitconfig",
    ".config/git",
    // programs the owner runs by name (`just install` links codehead here), desktop launchers
    ".local/bin",
    "bin",
    ".local/share/applications",
    // Python's user site: a `sitecustomize.py` there runs in each `python` of the owner
    ".local/lib",
    // fish's vendor functions and completions: a `git.fish` there wraps every `git`
    ".local/share/fish",
    // run on each `cd` with 0 prompt (mise hooks, direnv's direnvrc), or swap the package
    // index of each install (pip, uv)
    ".config/mise",
    ".config/direnv",
    ".config/uv",
    ".config/pip",
];

/// codehead's files in a checkout that judge the agent's work: read only for it.
pub(super) const JUDGED: [&str; 5] = ["checks.toml", "bench.toml", "sequences", "flows", "steps"];

/// What in a checkout runs as the owner later, outside the sandbox: the harnesses' project hooks,
/// plugins and MCP servers there, direnv on `cd`, editor tasks. The owner's setup, so the agent
/// writes them: `later_guard` names each 1 that came or changed at the turn's end, the Changes
/// view ranks them critical (`changes::rank::RUNS_LATER`).
const RUNS_LATER: [&str; 17] = [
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
    ".helix",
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
