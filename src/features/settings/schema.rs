use super::Spec;

pub(super) const fn spec(key: &'static str, label: &'static str, help: &'static str, env: &'static str) -> Spec {
    Spec { key, label, help, env }
}

/// The plain fields, then the alias boxes.
pub(super) const SPECS: [Spec; 46] = [
    spec(
        "notes",
        "notes",
        "directory of Markdown notes, ~ expands to home",
        "CODEHEAD_NOTES",
    ),
    spec(
        "styles",
        "styles",
        "directory of agent output styles",
        "CODEHEAD_STYLES",
    ),
    spec(
        "home",
        "home repo",
        "git repo with AGENTS.md (notes, other repos): every agent reads it",
        "CODEHEAD_HOME_REPO",
    ),
    spec(
        "repo",
        "repo",
        "repo of the new tab's where row, ~ expands to home; empty: the repo of the dir codehead starts in",
        "CODEHEAD_REPO",
    ),
    spec("agent", "agent", "agent picked for a new thread", "CODEHEAD_AGENT"),
    spec(
        "prefix",
        "prefix",
        "prefix of new branches and worktrees",
        "CODEHEAD_PREFIX",
    ),
    spec(
        "ports",
        "ports",
        "dev servers: auto (portless when installed), portless, or block ($CODEHEAD_PORT only)",
        "CODEHEAD_PORTS",
    ),
    spec(
        "messages",
        "messages",
        "bubbles (boxes, yours on the right) or lines (name, bar)",
        "CODEHEAD_MESSAGES",
    ),
    spec(
        "thoughts",
        "thoughts",
        "hidden, folded (a click opens) or open · ctrl+. → t in a thread",
        "CODEHEAD_THOUGHTS",
    ),
    spec(
        "edits",
        "your edits",
        "what an agent gets told of edits since its last turn: off, files or diff",
        "CODEHEAD_EDITS",
    ),
    spec(
        "editor",
        "editor",
        "IDE for e (changes, files) and menu → IDE: auto, or code, codium, cursor, zed, idea, flow …, terminal ($EDITOR), or a path",
        "CODEHEAD_EDITOR",
    ),
    spec(
        "previews",
        "previews",
        "files view: images + pdf drawn as images: auto (Ghostty, kitty, Rio, iTerm2, WezTerm, sixel terminals), kitty, iterm2, sixel, or off",
        "CODEHEAD_PREVIEWS",
    ),
    spec(
        "classify",
        "classifier",
        "changes view tabs (critical · high · medium · low) + order · <harness>[:<model>], api:<endpoint>:<model> (ollama, lmstudio, vllm, llamacpp or a URL), an agent, off · empty: the default agent's harness, cheapest model",
        "CODEHEAD_CLASSIFY",
    ),
    spec(
        "review",
        "reviewer",
        "changes view V: reviews the diff · <harness>[:<model>], api:<endpoint>:<model> (ollama, lmstudio, vllm, llamacpp or a URL), an agent, off · empty: the default agent's harness, cheapest model",
        "CODEHEAD_REVIEW",
    ),
    spec(
        "commit",
        "commit drafts",
        "commit messages of the changes view (commit thread, commit all, the commit box) · <harness>[:<model>], api:<endpoint>:<model> (ollama, lmstudio, vllm, llamacpp or a URL), an agent, off · empty: the default agent's harness, cheapest model",
        "CODEHEAD_COMMIT",
    ),
    spec(
        "handoff",
        "handoff",
        "> handoff documents, > compact summaries, reads of earlier threads · <harness>[:<model>], api:<endpoint>:<model> (ollama, lmstudio, vllm, llamacpp or a URL), an agent, off · empty: the default agent's harness, cheapest model",
        "CODEHEAD_HANDOFF",
    ),
    spec(
        "workers",
        "workers",
        "the workers tool: read-only research with citations · a harness (api: reads 0 files), an agent, off",
        "CODEHEAD_WORKERS",
    ),
    spec(
        "endpoints",
        "endpoints",
        "OpenAI-compatible servers besides ollama, lmstudio, vllm, llamacpp: name=url, … · side jobs: api:<name>:<model> · OpenCode agents: model <name>/<model>",
        "CODEHEAD_ENDPOINTS",
    ),
    spec(
        "sandbox",
        "sandbox",
        "os: every harness in bubblewrap / Seatbelt · container: Docker / Podman · ssh:<host>: the thread's host on that box · provider:<name>: a box from ~/.config/codehead/providers/<name> · off",
        "CODEHEAD_SANDBOX",
    ),
    spec(
        "sandbox_access",
        "access",
        "outside a thread's repos: open (read + write) · read (read only) · private (other repos hidden) · per thread: menu → sandbox access",
        "",
    ),
    spec(
        "network",
        "network",
        "sandboxed agents: on (every host), or allow (only the hosts below, through codehead's proxy)",
        "CODEHEAD_NETWORK",
    ),
    spec(
        "network_allow",
        "allowed hosts",
        "network allow: hosts, space separated: crates.io *.npmjs.org .github.com localhost:4000 (host:port: that port only; the harnesses' own APIs always pass, never for Claude Code's shell commands)",
        "",
    ),
    spec(
        "sandbox_write",
        "more writes",
        "paths sandboxed agents also write in, space separated (worktree, temp, caches: always)",
        "",
    ),
    spec(
        "sandbox_read",
        "read only",
        "paths sandboxed agents read but never write, space separated",
        "",
    ),
    spec(
        "sandbox_deny",
        "more hidden",
        "paths 0 sandboxed agent reads, space separated (~/.ssh, ~/.aws, ~/.config/gh: always)",
        "",
    ),
    spec(
        "setup_read",
        "setup reads",
        "paths a worktree's setup script reads in its sandbox, space separated (.env: relative to the main checkout); others: a blocked path",
        "",
    ),
    spec(
        "container_image",
        "container image",
        "sandbox container, 0 .devcontainer/ in the repo: this image (default mcr.microsoft.com/devcontainers/base:ubuntu)",
        "",
    ),
    spec(
        "keys.menu",
        "menu",
        "opens the menu: F7-F12, ctrl+<letter>, alt+<letter> (not 1 codehead binds already)",
        "CODEHEAD_MENU_KEY",
    ),
    spec(
        "keys.command",
        "commands",
        "opens the command dropdown in a prompt: 1 symbol",
        "CODEHEAD_COMMAND_KEY",
    ),
    spec(
        "colors.scheme",
        "scheme",
        "preset: ember, lavender, coral or amber",
        "CODEHEAD_SCHEME",
    ),
    spec(
        "colors.accent",
        "accent",
        "focus and selection: the cursor row, the active tab, the focused border",
        "",
    ),
    spec("colors.on_accent", "on_accent", "text on an accent pill", ""),
    spec(
        "colors.base",
        "base",
        "the terminal bg the colors assume: tints mix into it (0 cell painted)",
        "",
    ),
    spec("colors.surface0", "surface0", "inputs, unfocused tabs and rows", ""),
    spec(
        "colors.surface1",
        "surface1",
        "the row under the mouse, the input bubble's border",
        "",
    ),
    spec("colors.surface2", "surface2", "bars, tracks", ""),
    spec("colors.overlay0", "overlay0", "borders, dividers", ""),
    spec("colors.subtext0", "subtext0", "hints, labels, times", ""),
    spec("colors.text", "text", "normal text", ""),
    spec("colors.red", "red", "errors, failed, deleted, closed, critical", ""),
    spec(
        "colors.peach",
        "peach",
        "caution: quota 70%+, high findings, unsaved, shell mode",
        "",
    ),
    spec(
        "colors.yellow",
        "yellow",
        "waits on you: blocked, questions, gates, unpushed",
        "",
    ),
    spec("colors.green", "green", "done, passed, added, open PRs", ""),
    spec("colors.teal", "teal", "renamed files", ""),
    spec(
        "colors.sky",
        "sky",
        "under way and references: running checks, links, code, modified files",
        "",
    ),
    spec("colors.mauve", "mauve", "merged PRs", ""),
];

#[cfg(test)]
pub(crate) const PLAIN: usize = SPECS.len();

/// Groups: the 1st field, the title, what the group sets.
pub(super) const SECTIONS: [(usize, &str, &str); 7] = [
    (
        0,
        "paths",
        "where codehead reads notes, output styles and the home repo",
    ),
    (3, "new threads", "defaults of the new tab and the agent form"),
    (
        7,
        "thread view",
        "how messages and thoughts look, your edits, the IDE, previews",
    ),
    (
        12,
        "side jobs",
        "who runs codehead's own model calls: any harness, or an OpenAI-compatible server (llama.cpp, Ollama …)",
    ),
    (18, "sandbox", "what agents may read, write and reach"),
    (26, "keys", "keys of every screen"),
    (28, "colors", "a preset; a set field below overrides 1 of its colors"),
];

/// The alias group, after the plain fields.
pub(super) const ALIASES: (&str, &str) = (
    "path aliases",
    "short names for directories: name/ → target/ · enter: edit / done · d: delete · enter on + add: add",
);

/// Fields and boxes: this many columns right of the group's heading.
pub(super) const INDENT: u16 = 2;
