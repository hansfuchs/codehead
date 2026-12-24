use super::*;

use std::io::{BufRead, BufReader};

#[test]
fn the_allowlist_matches_hosts_subhosts_and_both() {
    let allow = Allowlist::new(["crates.io".into(), "*.npmjs.org".into(), ".github.com".into()]);

    assert!(allow.allows("crates.io", 443));
    assert!(!allow.allows("static.crates.io", 443));
    assert!(allow.allows("registry.npmjs.org", 443));
    assert!(!allow.allows("npmjs.org", 443));
    assert!(allow.allows("github.com", 443));
    assert!(allow.allows("api.github.com", 443));
    assert!(!allow.allows("evilgithub.com", 443));
    assert!(Allowlist::default().allows("anything.example", 443));
}

/// `host:port`: that port only; `host`: every port.
#[test]
fn a_host_with_a_port_allows_that_port_only() {
    let allow = Allowlist::new(["localhost:4000".to_string(), "crates.io".to_string()]);

    assert!(allow.allows("localhost", 4000));
    assert!(!allow.allows("localhost", 5432));
    assert!(allow.allows("crates.io", 8443));
}

/// A list less the vendors' APIs: the API host refused, its other hosts still let through.
#[test]
fn a_list_without_hosts_refuses_them_first() {
    let allow = Allowlist::new([".anthropic.com".to_string(), "crates.io".to_string()]).without(["api.anthropic.com"]);

    assert!(!allow.allows("api.anthropic.com", 443));
    assert!(!allow.allows("API.anthropic.com.", 443));
    assert!(allow.allows("docs.anthropic.com", 443));
    assert!(allow.allows("crates.io", 443));
    assert!(
        !Allowlist::default()
            .without(["api.openai.com"])
            .allows("api.openai.com", 443)
    );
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
    if crate::infra::sandbox::skip_nested("loopback sockets") {
        return;
    }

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

/// Every public host, but this machine's: loopback only by name (the owner's local database).
#[test]
fn a_public_list_refuses_this_machine_unless_named() {
    if crate::infra::sandbox::skip_nested("loopback sockets") {
        return;
    }

    let open = serve_tcp(Allowlist::public(Vec::new())).unwrap();
    let named = serve_tcp(Allowlist::public(["127.0.0.1".to_string()])).unwrap();

    let ask = |port: u16| {
        let mut stream = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
        let mut answer = String::new();

        stream
            .write_all(b"CONNECT 127.0.0.1:9 HTTP/1.1\r\nHost: 127.0.0.1:9\r\n\r\n")
            .unwrap();
        let _ = std::io::Read::read_to_string(&mut stream, &mut answer);

        answer
    };

    assert!(ask(open).starts_with("HTTP/1.1 403"), "{}", ask(open));
    assert!(!ask(named).starts_with("HTTP/1.1 403"));
}

#[test]
fn local_addresses_include_tailnets_and_embedded_ipv4() {
    let local = |text: &str| super::local(&format!("{text}:1").parse().unwrap());

    assert!(local("127.0.0.1") && local("10.1.2.3") && local("100.100.1.1"));
    assert!(local("[::ffff:127.0.0.1]") && local("[64:ff9b::7f00:1]") && local("[fd00::1]"));
    assert!(!local("1.1.1.1") && !local("100.128.0.1") && !local("[2606:4700::1111]"));
}

/// A request head of any shape: a target or None, 0 panic; a parsed one has a host.
#[test]
fn any_request_head_parses_without_a_panic() {
    let pieces = [
        "CONNECT ",
        "GET ",
        "http://",
        "[",
        "]",
        ":",
        "443",
        "99999",
        "a.b",
        "/",
        " HTTP/1.1",
        "\r\n",
        "@",
        "",
    ];

    for text in crate::infra::fixture::random_texts(20_000, &pieces) {
        if let Some(target) = Target::parse(text.as_bytes()) {
            assert!(!target.host.is_empty(), "{text:?}");
        }
    }
}

/// 2000 generated lists and hosts: a denied host never goes through, case and a trailing dot change nothing.
#[test]
fn generated_lists_deny_first_and_name_only_their_hosts() {
    const PATTERNS: [&str; 6] = [
        "crates.io",
        "*.npmjs.org",
        ".github.com",
        "localhost:4000",
        "a.io",
        "evil.io",
    ];

    const HOSTS: [&str; 8] = [
        "crates.io",
        "registry.npmjs.org",
        "npmjs.org",
        "api.github.com",
        "github.com",
        "localhost",
        "notcrates.io",
        "a.io.evil.io",
    ];

    let mut random = crate::infra::fixture::Random::default();

    for _ in 0..2000 {
        let named: Vec<String> = (0..random.below(3))
            .map(|_| random.pick(&PATTERNS).to_string())
            .collect();
        let denied = random.pick(&PATTERNS);
        let allow = if random.below(2) == 0 {
            Allowlist::new(named.clone())
        } else {
            Allowlist::public(named.clone())
        }
        .without([denied]);
        let host = random.pick(&HOSTS);
        let port = [443, 4000][random.below(2)];

        let through = allow.allows(host, port);

        assert_eq!(through, allow.allows(&format!("{}.", host.to_uppercase()), port));

        if matches_any(&[denied.to_string()], host, port) {
            assert!(!through, "{denied} denied, {host} through");
        }

        if through && !allow.public {
            assert!(names_host(&named, host), "{named:?} let {host} through");
        }
    }
}

/// HOST ends with a name 1 of PATTERNS lists (its port and wildcard dropped).
fn names_host(patterns: &[String], host: &str) -> bool {
    patterns.iter().any(|pattern| {
        let name = pattern.split(':').next().unwrap_or_default();

        host.ends_with(name.trim_start_matches("*.").trim_start_matches('.'))
    })
}

/// A client that keeps its proxy connection for a 2nd host: the 1st host's server never gets that request.
#[test]
fn a_plain_connection_carries_1_request() {
    if crate::infra::sandbox::skip_nested("loopback sockets") {
        return;
    }

    let upstream = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = upstream.local_addr().unwrap().port();
    let proxy = serve_tcp(Allowlist::new(["127.0.0.1".to_string()])).unwrap();
    let mut client = TcpStream::connect(("127.0.0.1", proxy)).unwrap();

    write!(
        client,
        "POST http://127.0.0.1:{port}/a HTTP/1.1\r\nHost: a\r\nContent-Length: 2\r\n\r\nhiGET http://b.test/ HTTP/1.1\r\n\r\n"
    )
    .unwrap();
    let (mut server, _) = upstream.accept().unwrap();
    let mut seen = Vec::new();

    server
        .set_read_timeout(Some(std::time::Duration::from_millis(300)))
        .unwrap();
    let _ = server.read_to_end(&mut seen);

    server
        .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nok")
        .unwrap();
    drop(server);
    let mut answer = String::new();

    client.read_to_string(&mut answer).unwrap();
    let seen = String::from_utf8_lossy(&seen);

    assert!(
        seen.contains("Connection: close") && seen.ends_with("\r\n\r\nhi"),
        "{seen}"
    );
    assert!(answer.ends_with("ok"), "{answer}");
}
