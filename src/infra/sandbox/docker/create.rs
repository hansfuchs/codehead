//! The request bodies the proxy checks: 0 privilege, 0 host namespace, 0 device, binds by the sandbox's rules.

use std::path::Path;

use serde_json::{Value, json};

use super::super::http::Head;
use super::mounts::{Bind, Guard};

/// The capabilities a container may add: networking tools, a debugger, scheduling. 0 admin, 0 module, 0 raw I/O.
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

/// The keys of `HostConfig` this check reads.
const HOST_KEYS: [&str; 19] = [
    "Binds",
    "Mounts",
    "Privileged",
    "Devices",
    "DeviceCgroupRules",
    "VolumesFrom",
    "CgroupParent",
    "Runtime",
    "MaskedPaths",
    "ReadonlyPaths",
    "CapAdd",
    "SecurityOpt",
    "RestartPolicy",
    "PidMode",
    "IpcMode",
    "UTSMode",
    "UsernsMode",
    "CgroupnsMode",
    "NetworkMode",
];

/// OBJECT spells each of the KNOWN keys their way: the daemon matches keys in any case (with Unicode folding).
fn spelled(object: &Value, known: &[&str]) -> Result<(), String> {
    let odd = |key: &&String| {
        !key.is_ascii()
            || known
                .iter()
                .any(|name| *name != key.as_str() && name.eq_ignore_ascii_case(key))
    };

    match object.as_object().and_then(|object| object.keys().find(odd)) {
        Some(key) => Err(format!("key {key}: not the API's spelling")),
        None => Ok(()),
    }
}

/// Checks BODY, the config of a new container, and rewrites its binds to the sandbox's rules. Err: why refused.
pub(super) fn container(body: &mut Value, guard: &Guard) -> Result<(), String> {
    spelled(body, &["HostConfig"])?;

    let Some(host) = body.get_mut("HostConfig").filter(|host| !host.is_null()) else {
        return Ok(());
    };

    privileges(host)?;

    let mut overlays = Vec::new();
    let mut bound = false;

    if let Some(binds) = host.get_mut("Binds").and_then(Value::as_array_mut) {
        for bind in binds.iter_mut() {
            let text = bind.as_str().ok_or("a bind that is not text")?;
            let (rewritten, more) = short_bind(text, guard)?;

            bound |= rewritten.starts_with('/');
            *bind = Value::String(rewritten);
            overlays.extend(more);
        }
    }

    if let Some(mounts) = host.get_mut("Mounts").and_then(Value::as_array_mut) {
        for mount in mounts.iter_mut() {
            overlays.extend(long_mount(mount, guard)?);
            bound |= mount["Type"] == "bind";
        }
    }

    // the daemon restarts a container without a call: 0 check of its bind sources then (`Guard::unmoved`)
    if bound && let Some(policy) = host.get_mut("RestartPolicy") {
        *policy = json!({ "Name": "no" });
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

/// New limits of a container, BODY: 0 privilege, 0 restart without a call.
pub(super) fn update(body: &Value) -> Result<(), String> {
    privileges(body)?;

    match body.pointer("/RestartPolicy/Name").and_then(Value::as_str) {
        None | Some("" | "no") => Ok(()),
        Some(name) => Err(format!("restart policy {name}: a restart checks 0 bind")),
    }
}

/// HOST gives 0 privilege the sandbox lacks.
fn privileges(host: &Value) -> Result<(), String> {
    spelled(host, &HOST_KEYS)?;

    if let Some(policy) = host.get("RestartPolicy") {
        spelled(policy, &["Name"])?;
    }

    let text = |key: &str| host.get(key).and_then(Value::as_str).unwrap_or_default();

    let listed = |key: &str| {
        host.get(key)
            .is_some_and(|value| !value.is_null() && value.as_array().is_none_or(|list| !list.is_empty()))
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

    // the daemon also takes 1 text for a list of 1
    let words = |key: &str| -> Result<Vec<String>, String> {
        match host.get(key) {
            None | Some(Value::Null) => Ok(Vec::new()),
            Some(Value::Array(list)) => Ok(list.iter().filter_map(Value::as_str).map(str::to_string).collect()),
            Some(_) => Err(format!("{key}: not a list")),
        }
    };

    for capability in words("CapAdd")? {
        let name = capability.to_ascii_uppercase();
        let name = name.strip_prefix("CAP_").unwrap_or(&name);
        if !CAPABILITIES.contains(&name) {
            return Err(format!("capability {capability}: max. {}", CAPABILITIES.join(", ")));
        }
    }

    for option in words("SecurityOpt")? {
        let label = option.starts_with("label") && !option.contains("disable");
        if !option.starts_with("no-new-privileges") && !label {
            return Err(format!("security option {option}"));
        }
    }

    Ok(())
}

/// A `Binds` entry TEXT: a named volume as is, a path checked and rewritten, with the mounts on top of it.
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

/// A `Mounts` entry: a bind checked and rewritten, a volume without driver options, a tmpfs. Ok: the mounts on top.
fn long_mount(mount: &mut Value, guard: &Guard) -> Result<Vec<Value>, String> {
    spelled(mount, &["Type", "Source", "Target", "ReadOnly", "VolumeOptions"])?;

    if let Some(options) = mount.get("VolumeOptions") {
        spelled(options, &["DriverConfig"])?;
    }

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
    spelled(body, &["Privileged"])?;

    if body.get("Privileged").and_then(Value::as_bool) == Some(true) {
        return Err("a privileged exec".into());
    }

    Ok(())
}

/// A new volume, BODY: the local driver without options (`type=none,o=bind` binds any path).
pub(super) fn volume(body: &Value) -> Result<(), String> {
    spelled(body, &["Driver", "DriverOpts"])?;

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

/// A build, HEAD: 0 host network, 0 cgroup of the host's, its options in the query only (a form body adds more).
pub(super) fn build(head: &Head) -> Result<(), String> {
    let form = head
        .header("content-type")
        .is_some_and(|kind| kind.to_ascii_lowercase().contains("form"));
    let host = head.query("networkmode").iter().any(|mode| mode == "host");
    let parent = head.query("cgroupparent").iter().any(|parent| !parent.is_empty());
    if form || host || parent {
        return Err("a build with the host's network, a cgroup parent or form options".into());
    }

    Ok(())
}

#[cfg(test)]
#[path = "docker_create_tests.rs"]
mod tests;
