//! The code rules of the system prompt (setting `lean_code`): the smallest complete change.
//! Adapted from ponytail (MIT, see `THIRD_PARTY_NOTICES.md`).

const RULES: &str = include_str!("lean_code.md");

/// How hard the rules push (setting `lean_code`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum LeanCode {
    Off,
    /// Build what was asked, name the smaller option.
    Lite,
    #[default]
    Full,
    /// Also question the request.
    Ultra,
}

impl LeanCode {
    pub(crate) fn parse(text: &str) -> Option<LeanCode> {
        match text.trim() {
            "off" => Some(LeanCode::Off),
            "lite" => Some(LeanCode::Lite),
            "full" => Some(LeanCode::Full),
            "ultra" => Some(LeanCode::Ultra),
            _ => None,
        }
    }
}

/// The level for an agent of HARNESS: off when its Claude Code loads the same rules as a plugin
/// (`claude_plugin`): the rules twice cost tokens and add nothing.
pub(crate) fn level_for(harness: &str) -> LeanCode {
    if harness == "claude" && claude_plugin() {
        return LeanCode::Off;
    }

    crate::infra::config::lean_code()
}

/// The rules block for LEVEL.
pub(crate) fn block(level: LeanCode) -> String {
    let tail = match level {
        LeanCode::Off => return String::new(),
        LeanCode::Lite => "Level lite: build what was asked. Name the smaller option in 1 line and let the owner pick.",
        LeanCode::Full => "",
        LeanCode::Ultra => {
            "Level ultra: before you build, push back on any part of the request the need does not justify."
        }
    };

    let mut text = format!("\n\n{}", RULES.trim_end());

    if !tail.is_empty() {
        text.push_str("\n\n");
        text.push_str(tail);
    }

    text
}

/// Claude Code's `SubagentStart` hook: its subagents get 0 `--append-system-prompt`, the hook
/// (`codehead lean-code <level>` at EXE) hands them the rules of LEVEL. The level goes in the
/// command: the hook runs in the agent's sandbox, maybe without the owner's config.
pub(crate) fn subagent_hook(exe: &std::path::Path, level: LeanCode) -> serde_json::Value {
    let exe = exe.display().to_string().replace('\'', "'\\''");
    let level = format!("{level:?}").to_lowercase();

    serde_json::json!({
        "SubagentStart": [{ "hooks": [{ "type": "command", "command": format!("'{exe}' lean-code {level}") }] }]
    })
}

/// `codehead lean-code <level>`: the hook's output, the rules of LEVEL as the subagent's
/// context. Off or 0 level: 0 output.
pub(crate) fn hook_main(level: &str) -> ! {
    let rules = block(LeanCode::parse(level).unwrap_or(LeanCode::Off));

    if !rules.is_empty() {
        println!("{}", hook_output(&rules));
    }

    std::process::exit(0)
}

fn hook_output(rules: &str) -> serde_json::Value {
    serde_json::json!({
        "hookSpecificOutput": { "hookEventName": "SubagentStart", "additionalContext": rules.trim_start() }
    })
}

/// The map of DIR for an agent's first message of a new conversation: files and symbols, max.
/// `MAP_BUDGET` chars. ctags missing or slower than `MAP_MAX`: None (the `repo_map` tool stays).
pub(crate) fn first_map(dir: &std::path::Path) -> Option<String> {
    let map = crate::domain::repo_map::build(dir, MAP_BUDGET, MAP_MAX).ok()?;

    Some(format!(
        "\n\n[codehead] Map of the repo (files, symbols; `repo_map` for more):\n{map}"
    ))
}

const MAP_BUDGET: usize = 2000;
const MAP_MAX: std::time::Duration = std::time::Duration::from_secs(3);

/// Claude Code loads the same rules itself: `enabledPlugins` of ~/.claude/settings.json holds
/// `ponytail@…` switched on.
pub(crate) fn claude_plugin() -> bool {
    let Some(home) = std::env::var_os("HOME") else {
        return false;
    };

    let Ok(text) = std::fs::read_to_string(std::path::Path::new(&home).join(".claude/settings.json")) else {
        return false;
    };

    plugin_enabled(&text)
}

fn plugin_enabled(settings: &str) -> bool {
    let Ok(value) = serde_json::from_str::<serde_json::Value>(settings) else {
        return false;
    };

    value["enabledPlugins"].as_object().is_some_and(|plugins| {
        plugins
            .iter()
            .any(|(name, on)| name.starts_with("ponytail@") && on.as_bool() == Some(true))
    })
}

#[cfg(test)]
#[path = "lean_code_tests.rs"]
mod tests;
