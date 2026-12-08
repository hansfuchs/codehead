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

/// The rules block for LEVEL. A Claude agent whose Claude Code loads the same rules as a plugin
/// (`claude_plugin`) gets 0 block: the rules twice cost tokens and add nothing.
pub(crate) fn block(level: LeanCode, claude_plugin: bool) -> String {
    let tail = match level {
        LeanCode::Off => return String::new(),
        _ if claude_plugin => return String::new(),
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
