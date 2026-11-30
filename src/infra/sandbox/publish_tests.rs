use std::io::{Read, Write};
use std::os::unix::net::UnixStream;

use super::Publish;

#[cfg(target_os = "linux")]
fn free_port() -> u16 {
    std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port()
}

fn echo_once(mut conn: impl Read + Write) {
    let mut buf = [0_u8; 5];

    conn.read_exact(&mut buf).unwrap();
    conn.write_all(&buf).unwrap();
}

/// Inside: a connection to a port's socket reaches the server on localhost:PORT.
#[test]
fn a_socket_inside_reaches_the_local_port() {
    if crate::infra::sandbox::skip_nested("loopback sockets") {
        return;
    }

    let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = server.local_addr().unwrap().port();
    let dir = crate::infra::fixture::temp_dir("publish-inside");
    let publish = Publish {
        dir: dir.clone(),
        first: port,
        count: 1,
    };

    std::thread::spawn(move || echo_once(server.accept().unwrap().0));
    publish.serve_inside();

    let socket = std::fs::read_dir(&dir).unwrap().flatten().next().unwrap().path();
    let mut conn = UnixStream::connect(socket).unwrap();
    let mut ack = [0_u8; 1];
    let mut back = [0_u8; 5];

    conn.read_exact(&mut ack).unwrap();
    conn.write_all(b"hello").unwrap();
    conn.read_exact(&mut back).unwrap();

    assert_eq!((ack, &back), ([1], b"hello"));

    let _ = std::fs::remove_dir_all(&dir);
}

/// Outside: localhost:PORT reaches the bridge's socket for that port (bwrap only: Linux).
#[test]
#[cfg(target_os = "linux")]
fn the_local_port_outside_reaches_the_socket() {
    let port = free_port();
    let dir = crate::infra::fixture::temp_dir("publish-outside");
    let bridge = std::os::unix::net::UnixListener::bind(dir.join(format!("{port}-bridge"))).unwrap();
    let publish = Publish {
        dir: dir.clone(),
        first: port,
        count: 1,
    };

    // the bridge's side: its ack (a server answered inside), then the bytes
    std::thread::spawn(move || {
        let (mut conn, _) = bridge.accept().unwrap();

        conn.write_all(&[1]).unwrap();
        echo_once(conn);
    });

    publish.serve_outside();

    // the host binds on a thread of its own: a few tries
    let mut conn = (0..100)
        .find_map(|_| {
            std::thread::sleep(std::time::Duration::from_millis(20));
            std::net::TcpStream::connect(("127.0.0.1", port)).ok()
        })
        .unwrap();

    let mut back = [0_u8; 5];

    conn.write_all(b"world").unwrap();
    conn.read_exact(&mut back).unwrap();

    assert_eq!(&back, b"world");

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_bridge_args_round_trip() {
    let publish = Publish {
        dir: "/run/x/ports/t".into(),
        first: 47000,
        count: 10,
    };

    assert_eq!(Publish::parse(&publish.args()), Some(publish));
}

/// A symlink in the ports dir (the agent writes it) to another socket: never followed.
#[cfg(target_os = "linux")]
#[test]
fn a_symlink_in_the_ports_dir_is_never_followed() {
    let dir = crate::infra::fixture::temp_dir("publish-symlink");
    let elsewhere = dir.join("owner.sock");
    let _owner = std::os::unix::net::UnixListener::bind(&elsewhere).unwrap();
    let ports = dir.join("ports");

    std::fs::create_dir_all(&ports).unwrap();
    std::os::unix::fs::symlink(&elsewhere, ports.join("3000-x")).unwrap();

    assert!(super::newest(&ports, 3000).is_none());

    let _ = std::fs::remove_dir_all(&dir);
}
