//! The sandboxes' SSH agent proxies: 1 per host process, and 1 per space that signs with the space's key only.

use crate::engine::store::Thread;
use crate::infra::sandbox::{Backend, Endpoint, Policy};

/// The SSH agent proxies' sockets in the run dir.
pub(super) const SOCKETS: &str = "ssh-agent";

/// POLICY with the SSH agent proxy of THREAD. 0 agent of the owner's, or a container sandbox: as is.
pub(super) fn attach(backend: &Backend, thread: Option<&Thread>, policy: &mut Policy) {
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
    let space = thread.and_then(|thread| thread.space.as_deref());
    let keys = space.map(space_keys);

    // the keys in the name: a changed `ssh_key` of the space gets a proxy of its own
    let socket = dir.join(format!(
        "{}-{:x}.sock",
        std::process::id(),
        super::network::key(&(space, &keys))
    ));

    let served = super::network::started(&format!("ssh-agent:{}", socket.display()), || {
        crate::infra::sandbox::ssh_agent::serve(&socket, upstream, keys).map(|()| Endpoint::Unix(socket.clone()))
    });
    if served.is_none() {
        return;
    }

    policy.read.push(socket.clone());
    policy.ssh_agent = Some(socket);
}

/// The public keys of SPACE (base64 blobs). 0 key, 0 such space, 0 `.pub` file: none (the agent signs 0).
fn space_keys(space: &str) -> Vec<String> {
    let Ok(Some(space)) = crate::domain::spaces::find(Some(space)) else {
        return Vec::new();
    };
    if space.github.ssh_key.is_empty() {
        return Vec::new();
    }

    let key = crate::infra::config::expand(&space.github.ssh_key);
    let public = std::fs::read_to_string(format!("{}.pub", key.display())).unwrap_or_default();

    public_blob(&public).into_iter().collect()
}

/// The key blob (base64) of a public key file's TEXT: `type blob [comment]`.
pub(crate) fn public_blob(text: &str) -> Option<String> {
    text.split_whitespace().nth(1).map(str::to_string)
}

#[cfg(test)]
#[path = "sandbox_ssh_agent_tests.rs"]
mod tests;
