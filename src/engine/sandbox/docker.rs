//! The Docker proxy of a sandbox (`infra::sandbox::docker`): 1 per policy of this host process,
//! its binds checked against that policy's rules.

use std::path::PathBuf;

use crate::infra::sandbox::docker::{Docker, Guard};
use crate::infra::sandbox::{Backend, Endpoint, Policy};

/// The Docker proxies' sockets in the run dir: hidden in every sandbox but its own (another
/// sandbox's proxy binds what its rules let through).
pub(super) const SOCKETS: &str = "docker";

/// POLICY of THREAD with its Docker proxy: `DOCKER_HOST` set, the socket read, the CLI's
/// config dir written. 0 Docker on this machine, a container sandbox: as is.
pub(super) fn attach(backend: &Backend, thread: &str, policy: &mut Policy) {
    if matches!(backend, Backend::Container(_)) {
        return;
    }

    let Some(upstream) = crate::infra::sandbox::docker::upstream() else {
        return;
    };

    let base = crate::engine::data_dir().join("docker");
    let config = base.join("config");
    let empty = base.join("empty");

    if crate::infra::sandbox::docker::write_config(&config).is_err() || std::fs::write(&empty, "").is_err() {
        return;
    }

    // temp dir: the sandbox writes there, a bind of it reaches 0 more
    let temp = [std::env::temp_dir(), PathBuf::from("/tmp"), PathBuf::from("/var/tmp")];
    let roots: Vec<PathBuf> = [crate::infra::config::home()]
        .iter()
        .chain(&temp)
        .filter_map(|root| root.canonicalize().ok())
        .collect();
    let mut guard = Guard {
        rules: policy.rules(),
        roots,
        empty,
        own: None,
    };

    let dir = crate::engine::run_dir().join(SOCKETS);
    let _ = std::fs::create_dir_all(&dir);

    // short: a socket path holds max. 104 bytes
    let Ok(dir) = dir.canonicalize() else { return };
    let socket = dir.join(format!("{:016x}.sock", key(thread, &guard)));

    guard.own = Some(socket.clone());

    let served = super::network::started(&format!("docker:{}", socket.display()), || {
        crate::infra::sandbox::docker::serve(&socket, upstream, guard).map(|()| Endpoint::Unix(socket.clone()))
    });

    if served.is_none() {
        return;
    }

    policy.read.push(socket.clone());
    policy.write.push(config.clone());
    policy.docker = Some(Docker { socket, config });
}

/// The proxy's key: THREAD, this process, GUARD (an edited rule: a proxy of its own).
fn key(thread: &str, guard: &Guard) -> u64 {
    use std::hash::{Hash, Hasher};

    let mut hasher = std::hash::DefaultHasher::new();

    (thread, std::process::id(), guard).hash(&mut hasher);
    hasher.finish()
}
