//! The SSH agent proxy of the sandboxes (`infra::sandbox::ssh_agent`): 1 per host process, its
//! rules the same for each thread.

use crate::infra::sandbox::{Backend, Endpoint, Policy};

/// The SSH agent proxies' sockets in the run dir.
const SOCKETS: &str = "ssh-agent";

/// POLICY with the SSH agent proxy: `SSH_AUTH_SOCK` set, the socket read. 0 agent of the owner's,
/// a container sandbox: as is.
pub(super) fn attach(backend: &Backend, policy: &mut Policy) {
    if matches!(backend, Backend::Container(_)) {
        return;
    }

    let Some(upstream) = crate::infra::sandbox::ssh_agent::upstream() else {
        return;
    };

    let dir = crate::engine::run_dir().join(SOCKETS);
    let _ = std::fs::create_dir_all(&dir);

    // short: a socket path holds max. 104 bytes
    let Ok(dir) = dir.canonicalize() else { return };
    let socket = dir.join(format!("{}.sock", std::process::id()));

    let served = super::network::started(&format!("ssh-agent:{}", socket.display()), || {
        crate::infra::sandbox::ssh_agent::serve(&socket, upstream).map(|()| Endpoint::Unix(socket.clone()))
    });

    if served.is_none() {
        return;
    }

    policy.read.push(socket.clone());
    policy.ssh_agent = Some(socket);
}
