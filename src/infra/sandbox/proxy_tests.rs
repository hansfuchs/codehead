use super::*;

use std::io::{BufRead, BufReader};

#[test]
fn the_allowlist_matches_hosts_subhosts_and_both() {
    let allow = Allowlist::new(["crates.io".into(), "*.npmjs.org".into(), ".github.com".into()]);

    assert!(allow.allows("crates.io"));
    assert!(!allow.allows("static.crates.io"));
    assert!(allow.allows("registry.npmjs.org"));
    assert!(!allow.allows("npmjs.org"));
    assert!(allow.allows("github.com"));
    assert!(allow.allows("api.github.com"));
    assert!(!allow.allows("evilgithub.com"));
    assert!(Allowlist::default().allows("anything.example"));
}

#[test]
fn targets_of_connect_and_absolute_requests() {
    let connect = Target::parse(b"CONNECT crates.io:443 HTTP/1.1\r\nHost: crates.io\r\n\r\n");
    let plain = Target::parse(b"GET http://example.com/x HTTP/1.1\r\n\r\n");
    let origin = Target::parse(b"GET /x HTTP/1.1\r\n\r\n");

    assert_eq!(
        connect,
        Some(Target {
            host: "crates.io".into(),
            port: 443,
            tunnel: true
        })
    );
    assert_eq!(
        plain,
        Some(Target {
            host: "example.com".into(),
            port: 80,
            tunnel: false
        })
    );
    assert_eq!(origin, None);
}

/// An echo server on localhost: its port.
fn echo_server() -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();

    std::thread::spawn(move || {
        for conn in listener.incoming().flatten() {
            let mut writer = conn.try_clone().unwrap();
            let mut reader = conn;
            let _ = std::io::copy(&mut reader, &mut writer);
        }
    });

    port
}

fn status_line(stream: &TcpStream) -> String {
    let mut line = String::new();

    BufReader::new(stream).read_line(&mut line).unwrap();
    line
}

#[test]
fn the_proxy_tunnels_to_an_allowed_host_and_refuses_the_rest() {
    let upstream = echo_server();
    let allowed = serve_tcp(Allowlist::new(["127.0.0.1".to_string()])).unwrap();
    let strict = serve_tcp(Allowlist::new(["crates.io".to_string()])).unwrap();

    let mut tunnel = TcpStream::connect(("127.0.0.1", allowed)).unwrap();

    write!(tunnel, "CONNECT 127.0.0.1:{upstream} HTTP/1.1\r\n\r\nping").unwrap();
    let head = status_line(&tunnel);

    let mut refused = TcpStream::connect(("127.0.0.1", strict)).unwrap();

    write!(refused, "CONNECT 127.0.0.1:{upstream} HTTP/1.1\r\n\r\n").unwrap();
    let denied = status_line(&refused);

    assert!(head.starts_with("HTTP/1.1 200"), "{head}");
    assert!(denied.starts_with("HTTP/1.1 403"), "{denied}");
}
