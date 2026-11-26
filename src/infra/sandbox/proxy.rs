//! codehead's HTTP proxy for sandboxes: `CONNECT host:port` (HTTPS) and absolute-form HTTP
//! requests, only to the hosts of its allowlist (empty: every host). It runs in the thread's
//! host, outside the sandbox. A Linux sandbox with 0 network reaches it through
//! `codehead sandbox-bridge` (a TCP port inside → the proxy's Unix socket outside).

use std::io::{Read, Write};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::Path;
use std::sync::Arc;

/// Max. bytes of a request head.
const HEAD_MAX: usize = 64 * 1024;

/// The hosts the proxy lets through: `example.com` (that host), `*.example.com` (its sub
/// hosts), `.example.com` (both). Empty: every host.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Allowlist(Vec<String>);

impl Allowlist {
    pub(crate) fn new(hosts: impl IntoIterator<Item = String>) -> Allowlist {
        Allowlist(
            hosts
                .into_iter()
                .map(|host| host.trim().to_ascii_lowercase())
                .filter(|host| !host.is_empty())
                .collect(),
        )
    }

    pub(crate) fn allows(&self, host: &str) -> bool {
        let host = host.trim_end_matches('.').to_ascii_lowercase();

        self.0.is_empty() || self.0.iter().any(|pattern| host_matches(pattern, &host))
    }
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
trait Duplex: Read + Write + Send + Sized + 'static {
    fn duplicate(&self) -> std::io::Result<Self>;
    fn close_write(&self);
}

impl Duplex for TcpStream {
    fn duplicate(&self) -> std::io::Result<Self> {
        self.try_clone()
    }

    fn close_write(&self) {
        let _ = self.shutdown(Shutdown::Write);
    }
}

impl Duplex for UnixStream {
    fn duplicate(&self) -> std::io::Result<Self> {
        self.try_clone()
    }

    fn close_write(&self) {
        let _ = self.shutdown(Shutdown::Write);
    }
}

/// The proxy on a Unix socket at PATH (an old socket file goes first), in its own thread.
pub(crate) fn serve_unix(path: &Path, allow: Allowlist) -> std::io::Result<()> {
    let _ = std::fs::remove_file(path);
    let listener = UnixListener::bind(path)?;
    let allow = Arc::new(allow);

    std::thread::spawn(move || {
        for conn in listener.incoming().flatten() {
            let allow = allow.clone();

            std::thread::spawn(move || handle(conn, &allow));
        }
    });

    Ok(())
}

/// The proxy on a free TCP port of localhost, in its own thread: the port.
pub(crate) fn serve_tcp(allow: Allowlist) -> std::io::Result<u16> {
    let listener = TcpListener::bind("127.0.0.1:0")?;
    let port = listener.local_addr()?.port();
    let allow = Arc::new(allow);

    std::thread::spawn(move || {
        for conn in listener.incoming().flatten() {
            let allow = allow.clone();

            std::thread::spawn(move || handle(conn, &allow));
        }
    });

    Ok(port)
}

/// 1 client connection: its request head, the target, then bytes both ways.
fn handle(mut client: impl Duplex, allow: &Allowlist) {
    let Some((head, rest)) = read_head(&mut client) else {
        return;
    };

    let Some(target) = Target::parse(&head) else {
        let _ = client.write_all(&reply(400, "codehead proxy: 0 target in the request\n"));

        return;
    };

    if !allow.allows(&target.host) {
        let text = format!("codehead sandbox: {} is not in network_allow\n", target.host);
        let _ = client.write_all(&reply(403, &text));

        return;
    }

    let Ok(mut upstream) = TcpStream::connect((target.host.as_str(), target.port)) else {
        let _ = client.write_all(&reply(
            502,
            &format!("codehead proxy: 0 connection to {}\n", target.host),
        ));

        return;
    };

    let sent = if target.tunnel {
        client.write_all(b"HTTP/1.1 200 Connection Established\r\n\r\n")
    } else {
        upstream.write_all(&head)
    };

    if sent.and_then(|()| upstream.write_all(&rest)).is_ok() {
        splice(client, upstream);
    }
}

/// Bytes A → B in a thread, B → A here; each side's end closes the other's write half.
fn splice(left: impl Duplex, right: impl Duplex) {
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
fn read_head(stream: &mut impl Read) -> Option<(Vec<u8>, Vec<u8>)> {
    let mut buf = Vec::new();
    let mut chunk = [0_u8; 4096];

    loop {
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

/// `codehead sandbox-bridge <socket> <port> -- <command…>`: inside a sandbox with 0 network,
/// localhost:PORT → the proxy's Unix SOCKET; the command runs as a child, its exit code is the
/// bridge's. Never returns.
pub(crate) fn bridge_main(args: &[String]) -> ! {
    let (socket, port, command) = match args {
        [socket, port, dashes, command @ ..] if dashes == "--" && !command.is_empty() => (socket, port, command),
        _ => fail("usage: codehead sandbox-bridge <socket> <port> -- <command…>"),
    };

    let port: u16 = port.parse().unwrap_or_else(|_| fail("sandbox-bridge: bad port"));
    let listener =
        TcpListener::bind(("127.0.0.1", port)).unwrap_or_else(|error| fail(&format!("sandbox-bridge: {error}")));
    let socket = std::path::PathBuf::from(socket);

    std::thread::spawn(move || {
        for conn in listener.incoming().flatten() {
            let socket = socket.clone();

            std::thread::spawn(move || bridge(conn, &socket));
        }
    });

    let status = std::process::Command::new(&command[0]).args(&command[1..]).status();

    std::process::exit(status.map_or(127, |status| status.code().unwrap_or(1)));
}

/// 1 connection of the bridge: CONN ↔ the proxy at SOCKET.
fn bridge(conn: TcpStream, socket: &Path) {
    if let Ok(proxy) = UnixStream::connect(socket) {
        splice(conn, proxy);
    }
}

fn fail(text: &str) -> ! {
    eprintln!("{text}");
    std::process::exit(2);
}

#[cfg(test)]
#[path = "proxy_tests.rs"]
mod tests;
