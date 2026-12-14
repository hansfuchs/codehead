//! The owner's own proxy (`HTTPS_PROXY` of codehead's process): codehead's proxy sends public
//! hosts through it, as the owner's other tools do (a company network reaches the internet only
//! that way). `NO_PROXY` hosts go direct.

use std::io::{Read, Write};
use std::net::TcpStream;
use std::sync::OnceLock;

/// Max. bytes of the upstream proxy's answer head.
const HEAD_MAX: usize = 16 * 1024;

/// Max. wait for the upstream proxy's connection and its answer.
const WAIT: std::time::Duration = std::time::Duration::from_secs(30);

#[derive(Debug, PartialEq, Eq)]
pub(super) struct Upstream {
    host: String,
    port: u16,
    /// `user:password` of the URL, base64: the `Proxy-Authorization` value.
    auth: Option<String>,
    /// `NO_PROXY` patterns: `example.com`, `.example.com`, `*`.
    bypass: Vec<String>,
    /// An `https://` proxy (TLS to the proxy) or another scheme (`socks5://`): codehead speaks
    /// neither, every tunnel fails (never direct: the owner routed the traffic through it).
    tls: bool,
}

impl Upstream {
    /// The proxy of this process's environment (read once). None: 0 proxy set.
    pub(super) fn from_env() -> Option<&'static Upstream> {
        static UPSTREAM: OnceLock<Option<Upstream>> = OnceLock::new();

        UPSTREAM.get_or_init(Upstream::of_env).as_ref()
    }

    fn of_env() -> Option<Upstream> {
        let url = env_var(&[
            "HTTPS_PROXY",
            "https_proxy",
            "ALL_PROXY",
            "all_proxy",
            "HTTP_PROXY",
            "http_proxy",
        ])?;
        let parsed = Upstream::parse(&url, &env_var(&["NO_PROXY", "no_proxy"]).unwrap_or_default());

        // a scheme codehead cannot speak (`socks5://`): every tunnel fails, never direct
        Some(parsed.unwrap_or(Upstream {
            host: url,
            port: 0,
            auth: None,
            bypass: Vec::new(),
            tls: true,
        }))
    }

    /// `http[s]://[user:password@]host[:port][/]` (`[v6]:port` too) and the `NO_PROXY` list.
    /// None: another scheme (`socks5://`).
    pub(super) fn parse(url: &str, no_proxy: &str) -> Option<Upstream> {
        let url = url.trim();
        let tls = url.starts_with("https://");
        let rest = url
            .strip_prefix("http://")
            .or_else(|| url.strip_prefix("https://"))
            .or_else(|| (!url.contains("://")).then_some(url))?;
        let authority = rest.split('/').next()?;

        let (auth, address) = match authority.rsplit_once('@') {
            Some((user, address)) => (Some(base64(user.as_bytes())), address),
            None => (None, authority),
        };

        let (host, port) = match address.rsplit_once(':') {
            Some((host, port)) if !port.contains(']') && (!host.contains(':') || host.ends_with(']')) => {
                (host, port.parse().ok()?)
            }
            _ => (address, if tls { 443 } else { 80 }),
        };

        let host = host.trim_start_matches('[').trim_end_matches(']');

        (!host.is_empty()).then(|| Upstream {
            host: host.to_string(),
            port,
            auth,
            tls,
            bypass: no_proxy
                .split(',')
                .map(|pattern| pattern.trim().to_ascii_lowercase())
                .filter(|pattern| !pattern.is_empty())
                .collect(),
        })
    }

    /// HOST goes direct (`NO_PROXY`).
    pub(super) fn bypass(&self, host: &str) -> bool {
        let host = host.to_ascii_lowercase();

        self.bypass.iter().any(|pattern| {
            let domain = pattern.trim_start_matches("*.").trim_start_matches('.');

            pattern == "*" || host == domain || host.ends_with(&format!(".{domain}"))
        })
    }

    /// A tunnel to HOST:PORT through this proxy (`CONNECT`). Err: 0 connection, or the proxy
    /// refused.
    pub(super) fn open(&self, host: &str, port: u16) -> std::io::Result<TcpStream> {
        if self.tls {
            return Err(std::io::Error::other(
                "upstream proxy: its scheme (https://, socks5://) is one codehead does not speak: set an http:// proxy",
            ));
        }

        let address = std::net::ToSocketAddrs::to_socket_addrs(&(self.host.as_str(), self.port))?
            .next()
            .ok_or_else(|| std::io::Error::other("upstream proxy: 0 address"))?;
        let mut stream = TcpStream::connect_timeout(&address, WAIT)?;
        let auth = self
            .auth
            .as_ref()
            .map_or_default(|auth| format!("Proxy-Authorization: Basic {auth}\r\n"));

        let request = format!("CONNECT {host}:{port} HTTP/1.1\r\nHost: {host}:{port}\r\n{auth}\r\n");

        // 1 write: a proxy may read the head in 1 go
        stream.write_all(request.as_bytes())?;
        stream.set_read_timeout(Some(WAIT))?;

        let head = answer_head(&mut stream)?;

        stream.set_read_timeout(None)?;

        let status = head.split_whitespace().nth(1).unwrap_or_default();
        if status != "200" {
            return Err(std::io::Error::other(format!("upstream proxy: {status}")));
        }

        Ok(stream)
    }
}

/// The 1st of NAMES set in this process's environment, not empty.
fn env_var(names: &[&str]) -> Option<String> {
    names
        .iter()
        .find_map(|name| std::env::var(name).ok().filter(|value| !value.is_empty()))
}

/// The answer head of STREAM, read 1 byte at a time: 0 byte of the tunnel read past it.
fn answer_head(stream: &mut TcpStream) -> std::io::Result<String> {
    let mut head = Vec::new();
    let mut byte = [0_u8; 1];

    while !head.ends_with(b"\r\n\r\n") {
        if head.len() > HEAD_MAX || stream.read(&mut byte)? == 0 {
            return Err(std::io::Error::other("upstream proxy: 0 answer"));
        }

        head.push(byte[0]);
    }

    Ok(String::from_utf8_lossy(&head).into_owned())
}

/// BYTES in base64 (standard alphabet, padded).
pub(super) fn base64(bytes: &[u8]) -> String {
    bytes.chunks(3).flat_map(base64_group).collect()
}

/// 1 to 3 bytes → 4 base64 characters (`=` for the missing ones).
fn base64_group(chunk: &[u8]) -> [char; 4] {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

    let group = chunk
        .iter()
        .enumerate()
        .fold(0_u32, |group, (i, byte)| group | u32::from(*byte) << (16 - 8 * i));

    std::array::from_fn(|i| {
        if i <= chunk.len() {
            ALPHABET[(group >> (18 - 6 * i) & 63) as usize] as char
        } else {
            '='
        }
    })
}

#[cfg(test)]
#[path = "upstream_tests.rs"]
mod tests;
