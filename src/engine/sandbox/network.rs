//! The network of a sandbox (`policy`): the proxy of this host process per thread, the
//! thread's published ports.

use std::sync::{Mutex, OnceLock};

use super::paths::HARNESS_HOSTS;

/// The proxies' sockets in the run dir: hidden in every sandbox but its own (another thread's
/// proxy would lend its allowlist).
pub(super) const PROXIES: &str = "proxies";

/// The published ports' sockets in the run dir: hidden in every sandbox but its own block's
/// (another thread's dev server).
pub(super) const PORTS: &str = "ports";
use crate::infra::sandbox::{Allowlist, Backend, Endpoint, Network};

/// The network of a sandbox: its own, through the proxy of this host (started once): every
/// public host, or (`network = "allow"`) the allowlist's. Naming a loopback host (a model
/// gateway on the owner's `localhost:4000`) keeps the owner's network: the sandbox's own
/// localhost is not the owner's. The proxy fails to start: 0 network, never the owner's.
/// Seatbelt and `on`: the owner's network as it is.
pub(super) fn network(backend: &Backend, thread: &str, settings: &crate::infra::config::Sandbox) -> Network {
    // bwrap: `on` too through the proxy (every public host): a sandbox shares 0 network
    // namespace with the owner (loopback services, abstract sockets: X11, session buses).
    // macOS has 0 namespace: a proxy-only rule closes the sandbox's own loopback too (a test's
    // dev server, a container's port) and every client that ignores the proxy env (JVM,
    // browsers, databases, UDP)
    let loopback = |host: &String| ["localhost", "127.0.0.1", "::1"].contains(&host.trim());
    let shared = matches!(backend, Backend::Seatbelt(_)) || settings.allow.iter().any(loopback);

    if !settings.strict && shared {
        return Network::On;
    }

    let allow = if settings.strict {
        strict_allowlist(settings)
    } else {
        Allowlist::public(settings.allow.iter().cloned())
    };

    match backend {
        // a container too: `--network none`, the bridge inside reaches the socket in the run dir
        Backend::Bwrap(_) | Backend::Container(_) => {
            // 1 socket per host process and allowlist: 2 hosts of 1 label never take over each
            // other's, an edited allowlist gets a proxy of its own
            let dir = crate::engine::run_dir().join(PROXIES);
            let socket = dir.join(format!("{thread}-{}-{}.proxy", std::process::id(), key(&allow)));
            let _ = std::fs::create_dir_all(&dir);

            started(&format!("unix:{}", socket.display()), || {
                crate::infra::sandbox::serve_unix(&socket, allow.clone()).map(|()| Endpoint::Unix(socket.clone()))
            })
        }
        Backend::Seatbelt(_) => started(&format!("tcp:{}", key(&allow)), || {
            crate::infra::sandbox::serve_tcp(allow.clone()).map(Endpoint::Tcp)
        }),
    }
    .map_or_else(|| Network::Proxy(Endpoint::Tcp(0)), Network::Proxy)
}

/// The model vendors' API hosts: the tools proxy denies them (`Policy::tools`).
pub(super) const VENDOR_APIS: [&str; 8] = [
    "api.anthropic.com",
    "api.openai.com",
    "api.x.ai",
    "api.moonshot.ai",
    "api.moonshot.cn",
    "openrouter.ai",
    "generativelanguage.googleapis.com",
    "api.deepseek.com",
];

/// The socket of the tools proxy of THREAD (`Policy::tools`): the strict allowlist less
/// `VENDOR_APIS`. `strict` only: on a public network an upload goes anywhere, the APIs too
/// (an app's own tests may call one). None: not strict, not bwrap, 0 proxy.
pub(super) fn tools(
    backend: &Backend,
    thread: &str,
    settings: &crate::infra::config::Sandbox,
) -> Option<std::path::PathBuf> {
    if !settings.strict || !matches!(backend, Backend::Bwrap(_)) {
        return None;
    }

    let allow = strict_allowlist(settings).without(VENDOR_APIS);
    let dir = crate::engine::run_dir().join(PROXIES);
    let socket = dir.join(format!("{thread}-{}-{}.proxy", std::process::id(), key(&allow)));
    let _ = std::fs::create_dir_all(&dir);

    match started(&format!("unix:{}", socket.display()), || {
        crate::infra::sandbox::serve_unix(&socket, allow.clone()).map(|()| Endpoint::Unix(socket.clone()))
    })? {
        Endpoint::Unix(path) => Some(path),
        Endpoint::Tcp(_) => None,
    }
}

/// The allowlist of `strict`: the owner's hosts and the harnesses' own.
fn strict_allowlist(settings: &crate::infra::config::Sandbox) -> Allowlist {
    Allowlist::new(
        settings
            .allow
            .iter()
            .cloned()
            .chain(HARNESS_HOSTS.iter().map(|host| (*host).to_string())),
    )
}

/// The port block from FIRST of thread family FAMILY, published (`infra::sandbox::Publish`) when
/// its sandbox (bwrap) has a network of its own; the host side listens once per family (a thread
/// and its sub-threads share 1 block). None: a shared network, a container.
pub(super) fn published(
    backend: &Backend,
    family: &str,
    first: u16,
    network: &Network,
) -> Option<crate::infra::sandbox::Publish> {
    static SERVED: Mutex<Vec<(String, u16)>> = Mutex::new(Vec::new());

    let (Backend::Bwrap(_), Network::Proxy(Endpoint::Unix(_))) = (backend, network) else {
        return None;
    };

    // per thread family (FAMILY: the root thread): 2 threads that got 1 block (a race) never share
    // a dir, the 2nd one's host waits for the port instead
    let dir = crate::engine::run_dir().join(PORTS).join(family);
    let publish = crate::infra::sandbox::Publish {
        dir: dir.clone(),
        first,
        count: crate::infra::worktree_setup::PORTS,
    };

    std::fs::create_dir_all(&dir).ok()?;

    let mut served = SERVED.lock().ok()?;

    // per family and block: a family unarchived onto a new block is served there too
    let key = (family.to_string(), first);

    if !served.contains(&key) {
        publish.serve_outside();
        served.push(key);
    }

    Some(publish)
}

/// A proxy of this process with an allow-all list on localhost: Claude Code's own sandbox
/// sends its traffic there with `network = "on"`.
pub(crate) fn open_proxy_port() -> Option<u16> {
    match started("open", || {
        crate::infra::sandbox::serve_tcp(Allowlist::default()).map(Endpoint::Tcp)
    }) {
        Some(Endpoint::Tcp(port)) => Some(port),
        _ => None,
    }
}

/// A short key of ALLOW: its proxy's name.
fn key(allow: &Allowlist) -> u64 {
    use std::hash::{Hash, Hasher};

    let mut hasher = std::hash::DefaultHasher::new();

    allow.hash(&mut hasher);
    hasher.finish()
}

/// The endpoint of the proxy KEY of this process: START runs once per key.
pub(super) fn started(key: &str, start: impl FnOnce() -> std::io::Result<Endpoint>) -> Option<Endpoint> {
    static PROXIES: OnceLock<Mutex<Vec<(String, Endpoint)>>> = OnceLock::new();
    let mut proxies = PROXIES.get_or_init(Mutex::default).lock().ok()?;

    if let Some((_, endpoint)) = proxies.iter().find(|(name, _)| name == key) {
        return Some(endpoint.clone());
    }

    let endpoint = start().ok()?;

    proxies.push((key.to_string(), endpoint.clone()));

    Some(endpoint)
}

#[cfg(test)]
#[path = "sandbox_network_tests.rs"]
mod tests;
