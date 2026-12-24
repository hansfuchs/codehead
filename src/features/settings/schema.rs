//! The settings of the codehead sections: 1 `Spec` per setting, in the order of the rows.

use super::kinds::{self, Kind};
use super::{Section, Spec};

const fn spec(key: &'static str, label: &'static str, help: &'static str) -> Spec {
    Spec::new(key, label, help)
}

/// A side job: who runs it.
const fn job(key: &'static str, label: &'static str, help: &'static str, env: &'static str) -> Spec {
    spec(key, label, help)
        .env(env)
        .kind(kinds::RUNNER)
        .unset("the lead agent's harness, else the 1st installed one, its cheapest model")
}

const fn color(key: &'static str, label: &'static str, help: &'static str) -> Spec {
    spec(key, label, help).kind(Kind::Color)
}

pub(super) const SPECS: [Spec; 57] = [
    spec("notes", "notes", "Directory of the Markdown notes. ~ is the home directory.")
        .env("CODEHEAD_NOTES")
        .kind(Kind::Path),
    spec("styles", "styles", "Directory of the agents' output styles.")
        .env("CODEHEAD_STYLES")
        .kind(Kind::Path),
    spec(
        "home",
        "home repo",
        "Git repo with an AGENTS.md (notes, other repos). Every agent reads it.",
    )
    .env("CODEHEAD_HOME_REPO")
    .kind(Kind::Path)
    .unset("none"),
    spec(
        "aliases",
        "path aliases",
        "Short names for directories: name/ in a prompt becomes its target/.",
    )
    .kind(kinds::ALIASES),
    spec("repo", "repo", "The repo a new thread starts in.")
        .env("CODEHEAD_REPO")
        .kind(Kind::Path)
        .unset("the repo of the directory codehead starts in"),
    spec("prefix", "branch prefix", "Prefix of new branches and worktrees.").env("CODEHEAD_PREFIX"),
    spec("ports", "ports", "How dev servers of a thread get their port.")
        .env("CODEHEAD_PORTS")
        .kind(kinds::PORTS),
    spec(
        "lean_code",
        "lean code",
        "How hard agents push for the smallest complete change. New sessions only.",
    )
    .env("CODEHEAD_LEAN_CODE")
    .kind(kinds::LEAN_CODE),
    spec(
        "density",
        "density",
        "Blank lines between the steps of an agent's added code.",
    )
    .env("CODEHEAD_DENSITY")
    .kind(kinds::DENSITY),
    spec("comments", "comments", "Comments of an agent longer than 1 line.")
        .env("CODEHEAD_COMMENTS")
        .kind(kinds::COMMENTS),
    spec("messages", "messages", "How the messages of a chat look.")
        .env("CODEHEAD_MESSAGES")
        .kind(kinds::MESSAGES),
    spec(
        "thoughts",
        "thoughts",
        "How much of an agent's thoughts the chat shows. In a thread: ctrl+. then t.",
    )
    .env("CODEHEAD_THOUGHTS")
    .kind(kinds::THOUGHTS),
    spec(
        "edits",
        "your edits",
        "What an agent hears of the edits you made since its last turn.",
    )
    .env("CODEHEAD_EDITS")
    .kind(kinds::EDITS),
    spec(
        "editor",
        "IDE",
        "IDE of e (changes, files) and of menu → IDE. Other: a command or a path.",
    )
    .env("CODEHEAD_EDITOR")
    .kind(kinds::EDITOR),
    spec(
        "code_editor",
        "code tab editor",
        "The code tab's editor: alt+1 starts it. Other: a command line.",
    )
    .env("CODEHEAD_CODE_EDITOR")
    .kind(kinds::CODE_EDITOR),
    spec(
        "terminals",
        "terminals",
        "Where the code tab's terminals are. p in the code tab's menu switches it too.",
    )
    .kind(kinds::TERMINALS),
    spec(
        "terminals_width",
        "terminals width",
        "Right of the editor: columns more than the new-thread pane has. A drag of the edge sets it.",
    )
    .unset("0"),
    spec(
        "terminals_height",
        "terminals height",
        "At the bottom: rows more (or, below 0, less) than a third of the tab. A drag of the title sets it.",
    )
    .unset("0"),
    spec(
        "previews",
        "previews",
        "Files view: how images and PDF pages get drawn.",
    )
    .env("CODEHEAD_PREVIEWS")
    .kind(kinds::PREVIEWS),
    spec("motion", "motion", "Animations: avatars, waves, spinners, morphs.")
        .env("CODEHEAD_MOTION")
        .kind(kinds::MOTION),
    job(
        "classify",
        "classifier",
        "Sorts the changes view: its tabs (critical, high, medium, low) and their order.",
        "CODEHEAD_CLASSIFY",
    ),
    job(
        "review",
        "reviewer",
        "Reviews the diff: V in the changes view.",
        "CODEHEAD_REVIEW",
    ),
    job(
        "commit",
        "commit drafts",
        "Writes the commit messages of the changes view: commit thread, commit all, the commit box.",
        "CODEHEAD_COMMIT",
    ),
    job(
        "handoff",
        "handoff",
        "Writes > handoff documents and > compact summaries, reads earlier threads.",
        "CODEHEAD_HANDOFF",
    ),
    job(
        "workers",
        "workers",
        "The workers tool: read-only research with citations. A server (api) reads 0 files.",
        "CODEHEAD_WORKERS",
    ),
    spec(
        "endpoints",
        "endpoints",
        "OpenAI-compatible servers of your own. A side job runs on 1; an OpenCode agent takes <name>/<model> as its model.",
    )
    .env("CODEHEAD_ENDPOINTS")
    .kind(kinds::ENDPOINTS),
    spec("sandbox", "sandbox", "Where the harnesses of a thread run.")
        .env("CODEHEAD_SANDBOX")
        .kind(kinds::SANDBOX),
    spec(
        "sandbox_access",
        "access",
        "What a sandboxed agent reaches outside its thread's repos. Per thread: menu → sandbox access.",
    )
    .kind(kinds::ACCESS)
    .unset("read"),
    spec("network", "network", "Hosts a sandboxed agent reaches.")
        .env("CODEHEAD_NETWORK")
        .kind(kinds::NETWORK),
    spec(
        "network_allow",
        "allowed hosts",
        "The hosts of network: allow. *.npmjs.org: every subdomain. localhost:4000: that port only. localhost alone: your whole network, LAN too. Claude Code's shell commands reach the listed hosts only.",
    )
    .kind(kinds::list("host", "hosts", "the harnesses' own APIs")),
    spec(
        "container_image",
        "container image",
        "Image of the sandbox container for a repo with 0 .devcontainer/.",
    )
    .unset("mcr.microsoft.com/devcontainers/base:ubuntu"),
    spec(
        "sandbox_write",
        "more writes",
        "Paths a sandboxed agent writes in too.",
    )
    .kind(kinds::path_list("the worktree, temp, caches")),
    spec(
        "sandbox_read",
        "read only",
        "Paths a sandboxed agent reads but never writes.",
    )
    .kind(kinds::path_list("")),
    spec("sandbox_deny", "hidden", "Paths 0 sandboxed agent reads.")
        .kind(kinds::path_list("~/.ssh, ~/.aws, ~/.config/gh")),
    spec(
        "setup_read",
        "setup reads",
        "Paths the setup script of a worktree reads in its sandbox. .env: relative to the main checkout. Every other path: blocked.",
    )
    .kind(kinds::path_list("")),
    spec(
        "keys.sidebar",
        "sidebar",
        "Opens the threads popup, again: closes it; works in the code tab's editor too. Press the key: F7 to F12, ctrl + a letter, alt + a letter (1 codehead binds to nothing else).",
    )
    .env("CODEHEAD_SIDEBAR_KEY")
    .kind(Kind::Key),
    spec(
        "keys.quick",
        "quick",
        "Opens the quick commands; works in the code tab's editor too. Press the key: F7 to F12, ctrl + a letter, alt + a letter (1 codehead binds to nothing else).",
    )
    .env("CODEHEAD_QUICK_KEY")
    .kind(Kind::Key),
    spec(
        "keys.command",
        "commands",
        "Opens the command dropdown in a prompt: 1 symbol.",
    )
    .env("CODEHEAD_COMMAND_KEY"),
    spec(
        "keys.notifications",
        "notifications",
        "Opens the notifications list, outside the code tab's editor. Press the key: F7 to F12, ctrl + a letter, alt + a letter (1 codehead binds to nothing else).",
    )
    .kind(Kind::Key),
    spec(
        "keys.terminal",
        "terminal",
        "In the code tab: from the editor to its terminal and back. Press the key: F7 to F12, ctrl + a letter, alt + a letter (1 codehead binds to nothing else).",
    )
    .kind(Kind::Key),
    spec(
        "colors.scheme",
        "scheme",
        "The preset. A color below overrides 1 of its colors.",
    )
    .env("CODEHEAD_SCHEME")
    .kind(kinds::SCHEME),
    color(
        "colors.accent",
        "accent",
        "Focus and selection: the cursor row, the active tab, the focused border.",
    ),
    color("colors.on_accent", "on_accent", "Text on an accent pill."),
    color(
        "colors.base",
        "base",
        "The terminal background the colors assume: tints mix into it (0 cell painted).",
    ),
    color("colors.surface0", "surface0", "Inputs, unfocused tabs and rows."),
    color(
        "colors.surface1",
        "surface1",
        "The row under the mouse, the border of the input bubble.",
    ),
    color("colors.surface2", "surface2", "Bars, tracks."),
    color("colors.overlay0", "overlay0", "Borders, dividers."),
    color("colors.subtext0", "subtext0", "Hints, labels, times."),
    color("colors.text", "text", "Normal text."),
    color("colors.red", "red", "Errors, failed, deleted, closed, critical."),
    color(
        "colors.peach",
        "peach",
        "Caution: quota 70%+, high findings, unsaved, shell mode.",
    ),
    color(
        "colors.yellow",
        "yellow",
        "Waits on you: blocked, questions, gates, unpushed.",
    ),
    color("colors.green", "green", "Done, passed, added, open PRs."),
    color("colors.teal", "teal", "Renamed files."),
    color(
        "colors.sky",
        "sky",
        "Under way and references: running checks, links, code, modified files.",
    ),
    color("colors.mauve", "mauve", "Merged PRs."),
];

const fn section(start: usize, title: &'static str, about: &'static str) -> Section {
    Section { start, title, about }
}

/// The sections: 1 entry of the rail each.
pub(super) const SECTIONS: [Section; 8] = [
    section(
        0,
        "paths",
        "Where codehead reads notes, output styles and the home repo.",
    ),
    section(4, "new threads", "Defaults of a new thread."),
    section(
        10,
        "thread view",
        "How a chat looks, your edits, the IDE, previews, motion.",
    ),
    section(
        20,
        "side jobs",
        "Who runs codehead's own model calls: a harness, or an OpenAI-compatible server (llama.cpp, Ollama …).",
    ),
    section(26, "sandbox", "Where agents run, what they reach."),
    section(
        31,
        "sandbox paths",
        "What sandboxed agents read and write besides their thread's repos.",
    ),
    section(35, "keys", "Keys of every screen."),
    section(40, "colors", "A preset, and its colors 1 by 1."),
];
