//! Devices: where a new thread runs (its sandbox tier). This machine (OS sandbox), a container,
//! the SSH host of the settings, each provider script (`~/.config/codehead/providers/<name>`).

use crate::infra::sandbox::Tier;

/// 1 place a thread runs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Device {
    pub tier: Tier,
    pub name: String,
    pub detail: String,
    /// The settings' tier: a thread runs here unless the owner picks another device.
    pub default: bool,
}

impl Device {
    fn of(tier: Tier, default: &Tier) -> Device {
        let (name, detail) = match &tier {
            Tier::Os => ("this machine".to_string(), "OS sandbox".to_string()),
            Tier::Off => ("this machine".to_string(), "⚠ unsandboxed".to_string()),
            Tier::Container => ("container".to_string(), "Docker / Podman".to_string()),
            Tier::Ssh(host) => (host.clone(), "ssh".to_string()),
            Tier::Provider(name) => (name.clone(), "provider".to_string()),
        };

        Device {
            default: tier == *default,
            tier,
            name,
            detail,
        }
    }

    /// QUERY matches the device: fuzzy over name, detail, tier. Empty: every device.
    pub(crate) fn matches(&self, query: &str) -> bool {
        let query = query.trim().to_lowercase();

        query.is_empty()
            || crate::domain::matcher::fuzzy(&query, &format!("{} {} {}", self.name, self.detail, self.tier.label()))
                .is_some()
    }
}

/// The devices: this machine, a container, the settings' tier (an SSH host, a provider, off),
/// then 1 per provider of PROVIDERS. Each tier once.
pub(crate) fn list(settings: &Tier, providers: &[String]) -> Vec<Device> {
    let mut tiers = vec![Tier::Os, Tier::Container, settings.clone()];

    tiers.extend(providers.iter().map(|name| Tier::Provider(name.clone())));

    let mut devices: Vec<Device> = Vec::new();

    for tier in tiers {
        if !devices.iter().any(|device| device.tier == tier) {
            devices.push(Device::of(tier, settings));
        }
    }

    devices
}

/// The devices of this machine's settings and provider scripts.
pub(crate) fn load() -> Vec<Device> {
    list(&crate::infra::sandbox::tier(), &provider_names())
}

/// The executable files of the providers dir with a valid name, sorted.
fn provider_names() -> Vec<String> {
    use std::os::unix::fs::PermissionsExt;

    let Ok(entries) = std::fs::read_dir(crate::infra::providers::dir()) else {
        return Vec::new();
    };

    let mut names: Vec<String> = entries
        .flatten()
        .filter(|entry| {
            entry
                .metadata()
                .is_ok_and(|meta| meta.is_file() && meta.permissions().mode() & 0o111 != 0)
        })
        .filter_map(|entry| entry.file_name().into_string().ok())
        .filter(|name| crate::infra::sandbox::valid_name(name))
        .collect();

    names.sort();
    names
}

#[cfg(test)]
#[path = "devices_tests.rs"]
mod tests;
