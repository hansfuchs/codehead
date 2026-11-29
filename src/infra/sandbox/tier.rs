//! The `sandbox` setting: where the agents of a thread run. `os` and `container` keep the host on
//! this machine and wrap each harness; `ssh:<host>` and `provider:<name>` move the host (and its
//! harnesses) to another box, the TUI attaches to its socket over SSH (`engine::remote`).

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) enum Tier {
    /// bubblewrap / Seatbelt around each harness.
    #[default]
    Os,
    /// 0 sandbox.
    Off,
    /// Each harness in Docker / Podman, the checkouts bind-mounted.
    Container,
    /// The host on this SSH target (`user@box`, a `~/.ssh/config` alias).
    Ssh(String),
    /// The host in a box a user script starts (`~/.config/codehead/providers/<name>`).
    Provider(String),
}

impl Tier {
    /// TEXT as a tier; None: 0 such tier (the settings say so).
    pub(crate) fn parse(text: &str) -> Option<Tier> {
        let text = text.trim();

        if let Some(host) = text.strip_prefix("ssh:") {
            return valid_host(host).then(|| Tier::Ssh(host.to_string()));
        }

        if let Some(name) = text.strip_prefix("provider:") {
            return valid_name(name).then(|| Tier::Provider(name.to_string()));
        }

        match text {
            "" | "os" => Some(Tier::Os),
            "off" => Some(Tier::Off),
            "container" => Some(Tier::Container),
            _ => None,
        }
    }

    /// The host runs on another box.
    pub(crate) fn moves_host(&self) -> bool {
        matches!(self, Tier::Ssh(_) | Tier::Provider(_))
    }

    /// The setting's text of the tier.
    pub(crate) fn label(&self) -> String {
        match self {
            Tier::Os => "os".into(),
            Tier::Off => "off".into(),
            Tier::Container => "container".into(),
            Tier::Ssh(host) => format!("ssh:{host}"),
            Tier::Provider(name) => format!("provider:{name}"),
        }
    }
}

/// An SSH target: `user@host`, `host`, `host:port` never (`~/.ssh/config` holds ports). 0 option
/// (`-oProxyCommand=…` runs a program), 0 space, 0 shell character.
pub(crate) fn valid_host(host: &str) -> bool {
    !host.is_empty()
        && !host.starts_with('-')
        && host
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || "@.-_".contains(character))
}

/// A provider name: a file name in the providers dir, 0 path.
pub(crate) fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && !name.starts_with('.')
        && name
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || "-_".contains(character))
}

/// The tier of the loaded settings ($`CODEHEAD_SANDBOX` first). An unknown text: `os` (the
/// settings refuse it when written).
pub(crate) fn current() -> Tier {
    Tier::parse(&crate::infra::config::sandbox_tier()).unwrap_or_default()
}

#[cfg(test)]
#[path = "sandbox_tier_tests.rs"]
mod tests;
