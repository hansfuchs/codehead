//! What an ACP agent in autopilot may run without the owner: everything but the calls that are
//! hard to take back. Those wait for an answer, like in supervised mode.

use serde_json::Value;

/// Shell commands that destroy work or reach past the project.
const RISKY: [&str; 22] = [
    r"\brm\s+(-[a-zA-Z]*[rf][a-zA-Z]*\s+)+(/|~|\$HOME|\.\.|\*)",
    r"\bgit\s+push\b.*(\s-f\b|--force)",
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

    !cmd.is_empty() && patterns().iter().any(|pattern| pattern.is_match(&cmd))
}

/// The host answers this permission request of an ACP agent in MODE itself: TOOL its name,
/// KIND the ACP kind (read, edit, execute, …).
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

/// TOOL (of the ACP KIND) is 1 of codehead's own MCP tools: `codehead` as its server, then 1 of
/// its tool names (`mcp__codehead__send`, `codehead_send`). A title that only mentions
/// codehead (a shell command's text) is not.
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
