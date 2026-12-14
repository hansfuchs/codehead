//! The SSH agent proxies of the sandboxes (`infra::sandbox::ssh_agent`): 1 per host process, and
//! 1 more per space of its threads that lists and signs with the space's key only.

use crate::engine::store::Thread;
use crate::infra::sandbox::{Backend, Endpoint, Policy};

/// The SSH agent proxies' sockets in the run dir.
const SOCKETS: &str = "ssh-agent";

/// POLICY with the SSH agent proxy of THREAD: `SSH_AUTH_SOCK` set, the socket read. 0 agent of
/// the owner's, a container sandbox: as is.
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
    let name = space.map_or_else(
        || format!("{}.sock", std::process::id()),
        |space| format!("{}-{space}.sock", std::process::id()),
    );
    let socket = dir.join(name);
    let keys = space.map(space_keys);

    let served = super::network::started(&format!("ssh-agent:{}", socket.display()), || {
        crate::infra::sandbox::ssh_agent::serve(&socket, upstream, keys).map(|()| Endpoint::Unix(socket.clone()))
    });
    if served.is_none() {
        return;
    }

    policy.read.push(socket.clone());
    policy.ssh_agent = Some(socket);
}

/// The keys of space SPACE (base64 blobs): its `ssh_key`'s public key. 0 key, 0 such space, 0
/// `.pub` file: none (the agent lists 0 key, signs 0).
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
