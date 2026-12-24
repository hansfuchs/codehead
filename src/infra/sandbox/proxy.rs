//! codehead's HTTP proxy for sandboxes, run outside in the thread's host: only to the hosts of its allowlist.

use std::io::{Read, Write};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::Path;
use std::sync::Arc;

/// Max. wait for a request head.
const HEAD_WAIT: std::time::Duration = std::time::Duration::from_secs(30);

/// Max. bytes of a request head.
const HEAD_MAX: usize = 64 * 1024;

/// The hosts the proxy lets through. Empty or `public`: every public host; a local or network host only by name.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) struct Allowlist {
    hosts: Vec<String>,
    public: bool,
    /// Hosts never let through, also on the list or public (`without`).
    denied: Vec<String>,
}

impl Default for Allowlist {
    fn default() -> Self {
        Allowlist::new(Vec::new())
    }
}

impl Allowlist {
    pub(crate) fn new(hosts: impl IntoIterator<Item = String>) -> Allowlist {
        let hosts: Vec<String> = hosts
            .into_iter()
            .map(|host| host.trim().to_ascii_lowercase())
            .filter(|host| !host.is_empty())
            .collect();

        Allowlist {
            public: hosts.is_empty(),
            hosts,
            denied: Vec::new(),
        }
    }

    /// This list less HOSTS (patterns as `new` takes them).
    pub(crate) fn without<'host>(mut self, hosts: impl IntoIterator<Item = &'host str>) -> Allowlist {
        self.denied
            .extend(hosts.into_iter().map(|host| host.trim().to_ascii_lowercase()));
        self
    }

    /// Every public host, and the local ones HOSTS names.
    pub(crate) fn public(hosts: impl IntoIterator<Item = String>) -> Allowlist {
        Allowlist {
            public: true,
            ..Allowlist::new(hosts)
        }
    }

    /// HOST at PORT goes through.
    pub(crate) fn allows(&self, host: &str, port: u16) -> bool {
        !matches_any(&self.denied, host, port) && (self.public || self.names(host, port))
    }

    /// HOST at PORT is on the list by name.
    fn names(&self, host: &str, port: u16) -> bool {
        matches_any(&self.hosts, host, port)
    }
}

/// HOST at PORT matches 1 of PATTERNS: `host` (any port) or `host:port` (that port only).
fn matches_any(patterns: &[String], host: &str, port: u16) -> bool {
    let host = host.trim_end_matches('.').to_ascii_lowercase();

    patterns.iter().any(|pattern| {
        let (name, only) = match pattern.rsplit_once(':') {
            Some((name, only)) if !name.contains(':') => (name, only.parse::<u16>().ok()),
            _ => (pattern.as_str(), None),
        };

        host_matches(name, &host) && only.is_none_or(|only| only == port)
    })
}

/// ADDR is on this machine or its local network: only a host the allowlist names reaches it.
pub(crate) fn local(addr: &std::net::SocketAddr) -> bool {
    match addr.ip() {
        std::net::IpAddr::V4(ip) => local_v4(ip),
        std::net::IpAddr::V6(ip) => local_v6(ip),
    }
}

/// Loopback, private, link-local, unspecified, CGNAT `100.64.0.0/10` (a tailnet's machines).
fn local_v4(ip: std::net::Ipv4Addr) -> bool {
    let [first, second, ..] = ip.octets();

    ip.is_loopback()
        || ip.is_private()
        || ip.is_link_local()
        || ip.is_unspecified()
        || (first == 100 && second & 0xc0 == 64)
}

/// Loopback, unspecified, unique local, link-local; an IPv4 inside one (`::ffff:127.0.0.1`, NAT64): as that IPv4.
fn local_v6(ip: std::net::Ipv6Addr) -> bool {
    let [high, second, .., third, fourth] = ip.segments();
    let nat64 = (high == 0x64 && second == 0xff9b)
        .then(|| std::net::Ipv4Addr::from((u32::from(third) << 16) | u32::from(fourth)));

    ip.to_ipv4_mapped().or(nat64).is_some_and(local_v4)
        || ip.is_loopback()
        || ip.is_unspecified()
        || ip.is_unique_local()
        || ip.is_unicast_link_local()
}

fn host_matches(pattern: &str, host: &str) -> bool {
    if let Some(suffix) = pattern.strip_prefix("*.") {
        return host.ends_with(&format!(".{suffix}"));
    }

    if let Some(domain) = pattern.strip_prefix('.') {
        return host == domain || host.ends_with(pattern);
    }

    host == pattern
}

/// A stream the proxy splices: TCP or Unix.
pub(super) trait Duplex: Read + Write + Send + Sized + 'static {
    fn duplicate(&self) -> std::io::Result<Self>;
    fn close_write(&self);
    fn read_timeout(&self, wait: Option<std::time::Duration>);
}

macro_rules! duplex {
    ($stream:ty) => {
        impl Duplex for $stream {
            fn duplicate(&self) -> std::io::Result<Self> {
                self.try_clone()
            }

            fn close_write(&self) {
                let _ = self.shutdown(Shutdown::Write);
            }

            fn read_timeout(&self, wait: Option<std::time::Duration>) {
                let _ = self.set_read_timeout(wait);
            }
        }
    };
}

duplex!(TcpStream);
duplex!(UnixStream);

/// The proxy on a Unix socket at PATH (an old socket file goes first), in its own thread.
pub(crate) fn serve_unix(path: &Path, allow: Allowlist) -> std::io::Result<()> {
    let _ = std::fs::remove_file(path);
    let listener = UnixListener::bind(path)?;

    serve(listener, move |conn| handle(conn, &allow));
    Ok(())
}

/// The proxy on a free TCP port of localhost, in its own thread: the port.
pub(crate) fn serve_tcp(allow: Allowlist) -> std::io::Result<u16> {
    let listener = TcpListener::bind("127.0.0.1:0")?;
    let port = listener.local_addr()?.port();

    serve(listener, move |conn| handle(conn, &allow));
    Ok(port)
}

/// A listener `serve` takes connections from: TCP or Unix.
pub(super) trait Listener: Send + 'static {
    type Conn: Duplex;

    fn take(&self) -> Option<Self::Conn>;
}

/// Each connection of LISTENER, on a thread of its own, spliced with what CONNECT opens.
pub(super) fn relay<Opened: Duplex>(
    listener: impl Listener,
    connect: impl Fn() -> Option<Opened> + Send + Sync + 'static,
) {
    serve(listener, move |conn| {
        if let Some(other) = connect() {
            splice(conn, other);
        }
    });
}

/// The next connection of LISTENER: a failed accept (0 fd left) is a pause, never the listener's end.
fn accepted<L: Listener>(listener: &L) -> L::Conn {
    loop {
        if let Some(conn) = listener.take() {
            return conn;
        }

        std::thread::sleep(std::time::Duration::from_millis(100));
    }
}

macro_rules! listener {
    ($listener:ty, $stream:ty) => {
        impl Listener for $listener {
            type Conn = $stream;

            fn take(&self) -> Option<$stream> {
                self.accept().ok().map(|(conn, _)| conn)
            }
        }
    };
}

listener!(TcpListener, TcpStream);
listener!(UnixListener, UnixStream);

/// Each connection of LISTENER, to HANDLE on a thread of its own, for the process's life.
pub(super) fn serve<L: Listener>(listener: L, handle: impl Fn(L::Conn) + Send + Sync + 'static) {
    let handle = Arc::new(handle);

    std::thread::spawn(move || {
        loop {
            let conn = accepted(&listener);
            let handle = handle.clone();

            std::thread::spawn(move || handle(conn));
        }
    });
}

/// 1 client connection: its request head, the target, then bytes both ways.
fn handle(mut client: impl Duplex, allow: &Allowlist) {
    // a client that never sends its head: its thread ends, never piles up in the host
    client.read_timeout(Some(HEAD_WAIT));

    let Some((head, rest)) = read_head(&mut client) else {
        return;
    };

    client.read_timeout(None);

    let Some(target) = Target::parse(&head) else {
        let _ = client.write_all(&reply(400, "codehead proxy: 0 target in the request\n"));

        return;
    };

    if !allow.allows(&target.host, target.port) {
        let text = format!(
            "codehead sandbox: {}:{} is not in network_allow\n",
            target.host, target.port
        );
        let _ = client.write_all(&reply(403, &text));

        return;
    }

    // the addresses resolved once and checked: the connect goes to these, never a 2nd lookup
    let addrs: Vec<std::net::SocketAddr> =
        std::net::ToSocketAddrs::to_socket_addrs(&(target.host.as_str(), target.port))
            .map_or_else(|_| Vec::new(), Iterator::collect);
    let on_this_network = addrs.iter().any(local);
    let named = allow.names(&target.host, target.port);

    // behind the owner's proxy, a name 0 local resolver knows could be an inside host of its network: only by name
    let unknown = addrs.is_empty() && super::upstream::Upstream::from_env().is_some();

    if !named && (on_this_network || unknown) {
        let why = if unknown {
            "resolves only behind the owner's proxy: name it in network_allow"
        } else {
            "is on this machine or its network"
        };

        let text = format!("codehead sandbox: {} {why}\n", target.host);
        let _ = client.write_all(&reply(403, &text));

        return;
    }

    // the owner's own proxy (a company network): public hosts through it, as the owner's tools go
    let chained = super::upstream::Upstream::from_env().filter(|chain| !on_this_network && !chain.bypass(&target.host));

    let connected = match chained {
        Some(chain) => chain.open(&target.host, target.port),
        None => TcpStream::connect(&addrs[..]),
    };

    let Ok(mut upstream) = connected else {
        let _ = client.write_all(&reply(
            502,
            &format!("codehead proxy: 0 connection to {}\n", target.host),
        ));

        return;
    };

    let request = super::http::Head::parse(&head).filter(|_| !target.tunnel);

    // a plain request: 1 per connection, the next one may name another host
    if let Some(request) = request.filter(|request| request.header("upgrade").is_none()) {
        let _ = forward(&request, rest, client, upstream);

        return;
    }

    let sent = if target.tunnel {
        client.write_all(b"HTTP/1.1 200 Connection Established\r\n\r\n")
    } else {
        upstream.write_all(&head)
    };

    if sent.and_then(|()| upstream.write_all(&rest)).is_ok() {
        splice(client, upstream);
    }
}

/// 1 plain request HEAD (REST: the bytes read past it) with its body to UPSTREAM, the answer to CLIENT, then the end.
fn forward(
    head: &super::http::Head,
    rest: Vec<u8>,
    mut client: impl Duplex,
    mut upstream: impl Duplex,
) -> std::io::Result<()> {
    let mut reader = std::io::BufReader::new(std::io::Cursor::new(rest).chain(client.duplicate()?));

    upstream.write_all(&head.bytes(None))?;
    super::http::copy_body(head, &mut reader, &mut upstream)?;

    let writer = upstream.duplicate()?;

    // a client that hangs up ends the call; what else it sends goes nowhere
    std::thread::spawn(move || {
        let _ = std::io::copy(&mut reader, &mut std::io::sink());

        writer.close_write();
    });

    let _ = std::io::copy(&mut upstream, &mut client);

    client.close_write();

    Ok(())
}

/// Bytes A → B in a thread, B → A here; each side's end closes the other's write half.
pub(super) fn splice(left: impl Duplex, right: impl Duplex) {
    let (Ok(mut left_reader), Ok(mut right_reader)) = (left.duplicate(), right.duplicate()) else {
        return;
    };

    let mut right_writer = right;
    let mut left_writer = left;

    let forward = std::thread::spawn(move || {
        let _ = std::io::copy(&mut left_reader, &mut right_writer);

        right_writer.close_write();
    });

    let _ = std::io::copy(&mut right_reader, &mut left_writer);

    left_writer.close_write();
    let _ = forward.join();
}

/// The request head (through the blank line) and the bytes read after it. None: 0 head.
pub(super) fn read_head(stream: &mut impl Duplex) -> Option<(Vec<u8>, Vec<u8>)> {
    let mut buf = Vec::new();
    let mut chunk = [0_u8; 4096];

    // 1 deadline for the whole head: a client sending 1 byte per pause never holds a thread long
    let deadline = std::time::Instant::now() + HEAD_WAIT;

    loop {
        let left = deadline
            .checked_duration_since(std::time::Instant::now())
            .filter(|left| !left.is_zero())?;

        stream.read_timeout(Some(left));
        let count = stream.read(&mut chunk).ok().filter(|count| *count > 0)?;

        buf.extend_from_slice(&chunk[..count]);

        if let Some(end) = buf.windows(4).position(|window| window == b"\r\n\r\n") {
            let rest = buf.split_off(end + 4);

            return Some((buf, rest));
        }

        if buf.len() > HEAD_MAX {
            return None;
        }
    }
}

/// Where a request goes.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Target {
    pub host: String,
    pub port: u16,
    /// `CONNECT`: a tunnel (the proxy answers 200, then splices).
    pub tunnel: bool,
}

impl Target {
    pub(super) fn parse(head: &[u8]) -> Option<Target> {
        let text = String::from_utf8_lossy(head);
        let mut words = text.lines().next()?.split_whitespace();
        let (method, uri) = (words.next()?, words.next()?);

        if method.eq_ignore_ascii_case("CONNECT") {
            let (host, port) = split_port(uri, 443)?;

            return Some(Target {
                host,
                port,
                tunnel: true,
            });
        }

        let rest = uri.strip_prefix("http://")?;
        let authority = rest.split('/').next()?;
        let (host, port) = split_port(authority, 80)?;

        Some(Target {
            host,
            port,
            tunnel: false,
        })
    }
}

/// `host:port` (or `[v6]:port`, or `host` with port FALLBACK) → (host, port).
fn split_port(authority: &str, fallback: u16) -> Option<(String, u16)> {
    let (host, port) = match authority.rsplit_once(':') {
        Some((host, port)) if !port.contains(']') => (host, port.parse().ok()?),
        _ => (authority, fallback),
    };

    let host = host.trim_start_matches('[').trim_end_matches(']');

    (!host.is_empty()).then(|| (host.to_string(), port))
}

fn reply(code: u16, text: &str) -> Vec<u8> {
    let reason = match code {
        400 => "Bad Request",
        403 => "Forbidden",
        _ => "Bad Gateway",
    };

    format!(
        "HTTP/1.1 {code} {reason}\r\ncontent-type: text/plain\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{text}",
        text.len()
    )
    .into_bytes()
}

/// `codehead sandbox-bridge`: localhost:PORT → the proxy's Unix socket, COMMAND as a child. Exits with its code.
pub(crate) fn bridge_main(args: &[String]) -> ! {
    let usage = "usage: codehead sandbox-bridge <socket> <port> [--publish <dir> <first> <count>] \
[--tools <socket> <port>] -- <command…>";

    let [socket, port, rest @ ..] = args else { fail(usage) };

    let (publish, rest) = match rest.split_at_checked(4) {
        Some((head, tail)) if head[0] == "--publish" => (
            Some(super::publish::Publish::parse(head).unwrap_or_else(|| fail(usage))),
            tail,
        ),
        _ => (None, rest),
    };

    let (tools, rest) = match rest {
        [flag, socket, port, tail @ ..] if flag == "--tools" => (Some((socket, port)), tail),
        _ => (None, rest),
    };

    let command = match rest {
        [dashes, command @ ..] if dashes == "--" && !command.is_empty() => command,
        _ => fail(usage),
    };

    if let Some(publish) = publish {
        publish.serve_inside();
    }

    for (socket, port) in std::iter::once((socket, port)).chain(tools) {
        bridge(socket, port);
    }

    let status = std::process::Command::new(&command[0]).args(&command[1..]).status();

    std::process::exit(status.map_or(127, |status| status.code().unwrap_or(1)));
}

/// Inside the sandbox: localhost PORT → the proxy's Unix SOCKET outside, in its own thread.
fn bridge(socket: &str, port: &str) {
    let port: u16 = port.parse().unwrap_or_else(|_| fail("sandbox-bridge: bad port"));
    let listener =
        TcpListener::bind(("127.0.0.1", port)).unwrap_or_else(|error| fail(&format!("sandbox-bridge: {error}")));
    let socket = std::path::PathBuf::from(socket);

    relay(listener, move || UnixStream::connect(&socket).ok());
}

fn fail(text: &str) -> ! {
    eprintln!("{text}");
    std::process::exit(2);
}

#[cfg(test)]
#[path = "proxy_tests.rs"]
mod tests;
