//! The bodies the proxy checks: a container's config (`containers/create`), an exec, a
//! volume. A container gets 0 privilege, 0 host namespace, 0 device; its binds follow the
//! sandbox's rules (`mounts`).

use std::path::Path;

use serde_json::{Value, json};

use super::mounts::{Bind, Guard};

/// The capabilities a container may add: networking tools, a debugger, scheduling. 0 admin,
/// 0 module, 0 raw I/O.
const CAPABILITIES: [&str; 5] = ["NET_ADMIN", "NET_RAW", "SYS_PTRACE", "SYS_NICE", "IPC_LOCK"];

/// The namespace modes that share the host's.
const NAMESPACES: [&str; 6] = [
    "PidMode",
    "IpcMode",
    "UTSMode",
    "UsernsMode",
    "CgroupnsMode",
    "NetworkMode",
];

/// The config of a new container, BODY: checked, its binds rewritten (real sources, read only
/// where the sandbox reads only, mounts on top of what it hides). Err: why refused.
pub(super) fn container(body: &mut Value, guard: &Guard) -> Result<(), String> {
    let Some(host) = body.get_mut("HostConfig").filter(|host| !host.is_null()) else {
        return Ok(());
    };

    privileges(host)?;

    let mut overlays = Vec::new();

    if let Some(binds) = host.get_mut("Binds").and_then(Value::as_array_mut) {
        for bind in binds.iter_mut() {
            let text = bind.as_str().ok_or("a bind that is not text")?;
            let (rewritten, more) = short_bind(text, guard)?;

            *bind = Value::String(rewritten);
            overlays.extend(more);
        }
    }

    if let Some(mounts) = host.get_mut("Mounts").and_then(Value::as_array_mut) {
        for mount in mounts.iter_mut() {
            overlays.extend(long_mount(mount, guard)?);
        }
    }

    if !overlays.is_empty() {
        let mounts = host
            .as_object_mut()
            .ok_or("HostConfig is not an object")?
            .entry("Mounts")
            .or_insert_with(|| json!([]));

        if let Some(mounts) = mounts.as_array_mut() {
            mounts.extend(overlays);
        }
    }

    Ok(())
}

/// HOST gives 0 privilege the sandbox lacks.
fn privileges(host: &Value) -> Result<(), String> {
    let text = |key: &str| host.get(key).and_then(Value::as_str).unwrap_or_default();

    let listed = |key: &str| {
        host.get(key)
            .and_then(Value::as_array)
            .is_some_and(|list| !list.is_empty())
    };

    if host.get("Privileged").and_then(Value::as_bool) == Some(true) {
        return Err("a privileged container".into());
    }

    for key in ["Devices", "DeviceCgroupRules", "VolumesFrom"] {
        if listed(key) {
            return Err(format!("{key}: the host's devices or another container's volumes"));
        }
    }

    for key in NAMESPACES {
        if text(key) == "host" {
            return Err(format!("{key} host: the host's namespace"));
        }
    }

    if !text("CgroupParent").is_empty() || !matches!(text("Runtime"), "" | "runc") {
        return Err("a cgroup parent or a runtime of its own".into());
    }

    for key in ["MaskedPaths", "ReadonlyPaths"] {
        if host.get(key).is_some_and(|value| !value.is_null()) {
            return Err(format!("{key}: the kernel's paths unmasked"));
        }
    }

    let words = |key: &str| -> Vec<String> {
        host.get(key)
            .and_then(Value::as_array)
            .map_or_default(|list| list.iter().filter_map(Value::as_str).map(str::to_string).collect())
    };

    for capability in words("CapAdd") {
        let name = capability.to_ascii_uppercase();
        let name = name.strip_prefix("CAP_").unwrap_or(&name);

        if !CAPABILITIES.contains(&name) {
            return Err(format!("capability {capability}: max. {}", CAPABILITIES.join(", ")));
        }
    }

    for option in words("SecurityOpt") {
        let label = option.starts_with("label") && !option.contains("disable");

        if !option.starts_with("no-new-privileges") && !label {
            return Err(format!("security option {option}"));
        }
    }

    Ok(())
}

/// A `Binds` entry TEXT (`src:dst[:opts]`): a named volume as is, a path checked and rewritten.
/// The mounts on top of it.
fn short_bind(text: &str, guard: &Guard) -> Result<(String, Vec<Value>), String> {
    let mut parts = text.splitn(3, ':');
    let (source, target) = (parts.next().unwrap_or_default(), parts.next().unwrap_or_default());
    let options: Vec<&str> = parts
        .next()
        .map_or_default(|options| options.split(',').filter(|option| !option.is_empty()).collect());

    if !source.starts_with('/') {
        return Ok((text.to_string(), Vec::new()));
    }

    let writable = !options.contains(&"ro");
    let bind = guard.bind(Path::new(source), target, writable)?;
    let mut kept: Vec<&str> = options
        .into_iter()
        .filter(|option| !matches!(*option, "ro" | "rw"))
        .collect();

    if !bind.writable {
        kept.push("ro");
    }

    let mut rewritten = format!("{}:{target}", bind.source.display());

    if !kept.is_empty() {
        rewritten = format!("{rewritten}:{}", kept.join(","));
    }

    Ok((rewritten, overlay_mounts(&bind)))
}

/// A `Mounts` entry MOUNT: a bind checked and rewritten, a volume without driver options, a
/// tmpfs. The mounts on top of it.
fn long_mount(mount: &mut Value, guard: &Guard) -> Result<Vec<Value>, String> {
    let kind = mount
        .get("Type")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string();

    match kind.as_str() {
        "bind" => {
            let source = mount
                .get("Source")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string();
            let target = mount
                .get("Target")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string();
            let writable = mount.get("ReadOnly").and_then(Value::as_bool) != Some(true);
            let bind = guard.bind(Path::new(&source), &target, writable)?;

            mount["Source"] = json!(bind.source);
            mount["ReadOnly"] = json!(!bind.writable);

            Ok(overlay_mounts(&bind))
        }
        "volume"
            if mount
                .pointer("/VolumeOptions/DriverConfig")
                .is_some_and(|config| !config.is_null()) =>
        {
            Err("a volume with a driver config: a bind in disguise".into())
        }
        "volume" | "tmpfs" | "image" => Ok(Vec::new()),
        other => Err(format!("a mount of type {other}")),
    }
}

/// The `Mounts` entries on top of BIND.
fn overlay_mounts(bind: &Bind) -> Vec<Value> {
    bind.overlays
        .iter()
        .map(|overlay| match &overlay.source {
            None => json!({ "Type": "tmpfs", "Target": overlay.target }),
            Some(source) => json!({
                "Type": "bind",
                "Source": source,
                "Target": overlay.target,
                "ReadOnly": !overlay.writable,
            }),
        })
        .collect()
}

/// An exec in a container, BODY: 0 privileged one.
pub(super) fn exec(body: &Value) -> Result<(), String> {
    if body.get("Privileged").and_then(Value::as_bool) == Some(true) {
        return Err("a privileged exec".into());
    }

    Ok(())
}

/// A new volume, BODY: the local driver without options (`type=none,o=bind` binds any path).
pub(super) fn volume(body: &Value) -> Result<(), String> {
    let driver = body.get("Driver").and_then(Value::as_str).unwrap_or_default();
    let options = body
        .get("DriverOpts")
        .and_then(Value::as_object)
        .is_some_and(|options| !options.is_empty());

    if !matches!(driver, "" | "local") || options {
        return Err("a volume with a driver or driver options: a bind in disguise".into());
    }

    Ok(())
}

#[cfg(test)]
#[path = "docker_create_tests.rs"]
mod tests;
