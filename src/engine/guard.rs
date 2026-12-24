//! What an ACP agent in autopilot may run without the owner: everything but calls that are hard to take back.

use serde_json::Value;

/// Shell commands that destroy work or reach past the project.
const RISKY: [&str; 22] = [
    r#"\brm\s+(-[a-zA-Z]*[rf][a-zA-Z]*\s+)+(--\s+)?["']?(/|~|\$HOME|\$\{HOME|\.\.|\*)"#,
    r#"\bgit\s+push\b.*(\s-[a-zA-Z]*f|--force|\s["']?\+\S)"#,
    r"\bgit\s+reset\s+--hard\b",
    r"\bgit\s+clean\s+-[a-zA-Z]*f",
    r"\bgit\s+branch\s+-D\b",
    r"\bgit\s+(checkout|restore)\s+(--\s+)?\.\s*$",
    r"\bgit\s+filter-(branch|repo)\b",
    r"\bgit\s+stash\s+(drop|clear)\b",
    r"\bsudo\b",
    r"\bdd\s+.*\bof=",
    r"\bmkfs\b",
    r"\bchmod\s+-R\s+777\b",
    r"\bchown\s+-R\b",
    r"(curl|wget)\b.*\|\s*(sh|bash|zsh)\b",
    r"\b(shutdown|reboot|halt|poweroff)\b",
    r"(?i)\bdrop\s+(database|table)\b",
    r">\s*/dev/sd",
    r"\bkill\s+-9\s+-1\b",
    r"\bnpm\s+publish\b",
    r"\bcargo\s+publish\b",
    r"\bgh\s+(repo\s+delete|release\s+delete)\b",
    r"\bterraform\s+destroy\b",
];

/// git's options before its subcommand: `git -C repo push` is a `git push`.
fn without_git_options(cmd: &str) -> std::borrow::Cow<'_, str> {
    static OPTIONS: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(
            r#"\bgit(\s+(-[Cc]|--(git-dir|work-tree|namespace|exec-path|config-env))\s+("[^"]*"|'[^']*'|\S+)|\s+-\S*)+\s"#,
        )
        .expect("git options regex")
    });

    OPTIONS.replace_all(cmd, "git ")
}

fn patterns() -> &'static Vec<regex::Regex> {
    static PATTERNS: std::sync::OnceLock<Vec<regex::Regex>> = std::sync::OnceLock::new();

    PATTERNS.get_or_init(|| {
        RISKY
            .iter()
            .filter_map(|pattern| regex::Regex::new(pattern).ok())
            .collect()
    })
}

/// A shell command of INPUT that is hard to take back.
pub(crate) fn risky(input: &Value) -> bool {
    let cmd = input["command"]
        .as_str()
        .map(String::from)
        .or_else(|| {
            input["command"]
                .as_array()
                .map(|parts| parts.iter().filter_map(Value::as_str).collect::<Vec<_>>().join(" "))
        })
        .unwrap_or_default();

    let cmd = without_git_options(&cmd);

    !cmd.is_empty() && patterns().iter().any(|pattern| pattern.is_match(&cmd))
}

/// The host answers this permission request of an ACP agent itself. KIND: the ACP kind (read, edit, execute, …).
pub(crate) fn auto_allow(mode: &str, tool: &str, kind: &str, input: &Value) -> bool {
    if own_tool(tool, kind) {
        return true;
    }

    let safe = matches!(kind, "read" | "search" | "think");

    match mode {
        "supervised" | "plan" => safe,
        "edits" => safe || kind == "edit",
        _ => !risky(input),
    }
}

/// Needs `codehead` as the server, then 1 of its tool names: a title that only mentions codehead is not enough.
pub(crate) fn own_tool(tool: &str, kind: &str) -> bool {
    // a familiar kind (execute, edit, …) is never an MCP tool of codehead
    if !matches!(kind, "" | "other") {
        return false;
    }

    let lower = tool.to_ascii_lowercase();
    let rest = [
        "mcp__codehead__",
        "codehead__",
        "codehead_",
        "codehead/",
        "codehead.",
        "codehead:",
    ]
    .iter()
    .find_map(|prefix| lower.strip_prefix(prefix));

    rest.is_some_and(|name| crate::engine::mcp::tool_names().iter().any(|own| own == name))
}

#[cfg(test)]
#[path = "guard_tests.rs"]
mod tests;
