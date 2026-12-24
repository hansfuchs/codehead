use std::io::{Read, Write};

use super::*;

#[test]
fn a_proxy_url_with_credentials_and_its_no_proxy_list() {
    let upstream = Upstream::parse("http://ada:secret@proxy.corp:3128/", "localhost, .corp.example").unwrap();

    assert_eq!(upstream.host, "proxy.corp");
    assert_eq!(upstream.port, 3128);
    assert_eq!(upstream.auth.as_deref(), Some("YWRhOnNlY3JldA=="));
    assert!(upstream.bypass("localhost"));
    assert!(upstream.bypass("git.corp.example"));
    assert!(!upstream.bypass("crates.io"));
    assert_eq!(Upstream::parse("socks5://proxy:1080", ""), None);
}

/// `[v6]:port`, a bare v6 address and `https://` (refused at open, never direct).
#[test]
fn v6_and_tls_proxies_parse() {
    let v6 = Upstream::parse("http://[::1]:3128", "").unwrap();
    let tls = Upstream::parse("https://proxy.corp", "").unwrap();

    assert_eq!((v6.host.as_str(), v6.port), ("::1", 3128));
    assert_eq!((tls.port, tls.tls), (443, true));
    assert!(tls.open("crates.io", 443).is_err());
}

#[test]
fn base64_pads_short_groups() {
    assert_eq!(base64(b"a"), "YQ==");
    assert_eq!(base64(b"ab"), "YWI=");
    assert_eq!(base64(b"abc"), "YWJj");
}

/// The tunnel: `CONNECT host:port` to the upstream, its 200 → the stream; a 407 → Err.
#[test]
fn open_tunnels_through_the_upstream() {
    if crate::infra::sandbox::skip_nested("loopback sockets") {
        return;
    }

    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();

    let server = std::thread::spawn(move || {
        let mut requests = Vec::new();

        for answer in [
            "HTTP/1.1 200 OK\r\n\r\n",
            "HTTP/1.1 407 Proxy Authentication Required\r\n\r\n",
        ] {
            let (mut conn, _) = listener.accept().unwrap();
            let mut buf = [0_u8; 512];
            let count = conn.read(&mut buf).unwrap();

            requests.push(String::from_utf8_lossy(&buf[..count]).into_owned());
            conn.write_all(answer.as_bytes()).unwrap();
        }

        requests
    });

    let upstream = Upstream::parse(&format!("http://127.0.0.1:{port}"), "").unwrap();

    let tunnel = upstream.open("crates.io", 443);
    let refused = upstream.open("crates.io", 443);

    assert!(tunnel.is_ok());
    assert!(refused.is_err());
    assert!(server.join().unwrap()[0].starts_with("CONNECT crates.io:443 HTTP/1.1\r\n"));
}

/// A proxy URL of any shape: an upstream or None, 0 panic.
#[test]
fn any_proxy_url_parses_without_a_panic() {
    let pieces = [
        "http://",
        "https://",
        "socks5://",
        "user:pw@",
        "@",
        "[",
        "]",
        ":",
        "::1",
        "3128",
        "x",
        "/",
        "",
    ];

    for text in crate::infra::fixture::random_texts(20_000, &pieces) {
        if let Some(upstream) = Upstream::parse(&text, &text) {
            assert!(!upstream.host.is_empty(), "{text:?}");
        }
    }
}

#[test]
fn percent_encoded_credentials_are_decoded() {
    let encoded = Upstream::parse("http://user:p%40ss+1@proxy:3128", "").unwrap();

    assert_eq!(encoded.auth, Some(base64(b"user:p@ss+1")));
    assert_eq!(encoded.host, "proxy");
}
