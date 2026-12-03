use super::*;

use std::sync::{Arc, Mutex};

#[test]
fn heads_name_their_call() {
    let head =
        Head::parse(b"POST /v1.47/containers/create?name=db HTTP/1.1\r\nHost: docker\r\nContent-Length: 2\r\n\r\n")
            .expect("head");
    let bare = Head::parse(b"GET /_ping HTTP/1.1\r\n\r\n").expect("head");

    assert_eq!(head.path(), "containers/create");
    assert_eq!(head.length(), Ok(Some(2)));
    assert_eq!(bare.path(), "_ping");
    assert_eq!(Head::parse(b"GET http://x/ HTTP/1.1\r\n\r\n"), None);
}

/// Each request leaves with `Connection: close`: the daemon ends the connection after its reply.
#[test]
fn heads_close_after_one_request() {
    let head =
        Head::parse(b"GET /info HTTP/1.1\r\nConnection: keep-alive\r\nUser-Agent: Docker\r\n\r\n").expect("head");

    let bytes = String::from_utf8(head.bytes(Some(4))).expect("text");

    assert_eq!(
        bytes,
        "GET /info HTTP/1.1\r\nUser-Agent: Docker\r\nContent-Length: 4\r\nConnection: close\r\n\r\n"
    );
}

#[test]
fn routes_let_dev_calls_through() {
    for (method, path, expected) in [
        ("GET", "containers/json", Route::Pass),
        ("POST", "containers/create", Route::Create),
        ("POST", "containers/abc/start", Route::Pass),
        ("POST", "containers/abc/attach", Route::Hijack),
        ("POST", "containers/abc/exec", Route::Exec),
        ("POST", "exec/abc/start", Route::Hijack),
        ("POST", "images/create", Route::Pass),
        ("POST", "images/ghcr.io/o/r/push", Route::Pass),
        ("POST", "build", Route::Pass),
        ("POST", "session", Route::Hijack),
        ("POST", "volumes/create", Route::Volume),
        ("PUT", "containers/abc/archive", Route::Pass),
        ("DELETE", "volumes/data", Route::Pass),
    ] {
        assert_eq!(routes::route(method, path), expected, "{method} {path}");
    }
}

#[test]
fn routes_refuse_the_daemons_setup() {
    for (method, path) in [
        ("POST", "swarm/init"),
        ("POST", "plugins/pull"),
        ("POST", "volumes/prune"),
        ("GET", "secrets"),
        ("POST", "containers/abc/../create"),
        ("POST", "containers%2Fcreate"),
        ("PATCH", "containers/abc"),
        ("POST", "containers/abc/bogus"),
    ] {
        assert!(
            matches!(routes::route(method, path), Route::Refuse(_)),
            "{method} {path}"
        );
    }
}

/// A chunked body goes through to its last chunk: 0 byte after it.
#[test]
fn chunked_bodies_end_at_their_last_chunk() {
    let head = Head::parse(b"POST /build HTTP/1.1\r\nTransfer-Encoding: chunked\r\n\r\n").expect("head");
    let mut reader: &[u8] = b"3\r\nabc\r\n0\r\n\r\nGET /secrets HTTP/1.1\r\n\r\n";
    let mut out = Vec::new();

    copy_body(&head, &mut reader, &mut out).expect("body");

    assert_eq!(out, b"3\r\nabc\r\n0\r\n\r\n");
}

/// A fake daemon at SOCKET: each request it reads goes to the log, its reply `{}`.
fn daemon(socket: &Path) -> Arc<Mutex<Vec<String>>> {
    let log = Arc::new(Mutex::new(Vec::new()));
    let listener = UnixListener::bind(socket).expect("daemon socket");
    let written = log.clone();

    std::thread::spawn(move || {
        for mut conn in listener.incoming().flatten() {
            let mut text = Vec::new();

            // the proxy keeps the connection open for the reply: the read ends at its timeout
            let _ = conn.set_read_timeout(Some(std::time::Duration::from_millis(300)));
            let _ = conn.read_to_end(&mut text);

            written
                .lock()
                .expect("log")
                .push(String::from_utf8_lossy(&text).into_owned());
            let _ = conn.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\n{}");
        }
    });

    log
}

fn call(socket: &Path, request: &str) -> String {
    let mut conn = UnixStream::connect(socket).expect("proxy");
    let mut reply = String::new();

    conn.write_all(request.as_bytes()).expect("request");
    let _ = conn.read_to_string(&mut reply);

    reply
}

#[test]
fn proxy_checks_each_call_before_the_daemon() {
    let dir = PathBuf::from(format!("/tmp/codehead-dk-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);

    std::fs::create_dir_all(&dir).expect("dir");

    let upstream = dir.join("up.sock");
    let socket = dir.join("proxy.sock");

    let log = daemon(&upstream);

    serve(&socket, upstream, Guard::default()).expect("proxy");

    let list = call(&socket, "GET /v1.47/containers/json HTTP/1.1\r\nHost: docker\r\n\r\n");
    let swarm = call(&socket, "POST /v1.47/swarm/init HTTP/1.1\r\nContent-Length: 0\r\n\r\n");
    let body = r#"{"Image":"x","HostConfig":{"Privileged":true}}"#;
    let privileged = call(
        &socket,
        &format!(
            "POST /v1.47/containers/create HTTP/1.1\r\nContent-Length: {}\r\n\r\n{body}",
            body.len()
        ),
    );
    let plain = r#"{"Image":"x"}"#;
    let created = call(
        &socket,
        &format!(
            "POST /v1.47/containers/create HTTP/1.1\r\nContent-Length: {}\r\n\r\n{plain}",
            plain.len()
        ),
    );

    let log = log.lock().expect("log").clone();

    assert!(list.starts_with("HTTP/1.1 200"), "{list}");
    assert!(
        swarm.starts_with("HTTP/1.1 403") && swarm.contains("codehead sandbox"),
        "{swarm}"
    );
    assert!(privileged.contains("a privileged container"), "{privileged}");
    assert!(created.starts_with("HTTP/1.1 200"), "{created}");
    assert_eq!(log.len(), 2, "{log:?}");
    assert!(log[0].contains("Connection: close"), "{}", log[0]);
    assert!(log[1].ends_with(plain), "{}", log[1]);

    let _ = std::fs::remove_dir_all(&dir);
}
