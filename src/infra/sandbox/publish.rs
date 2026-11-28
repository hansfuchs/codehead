//! A thread's ports seen from outside its own network: a dev server the agent starts inside the
//! sandbox answers on the owner's `localhost:PORT` (portless URLs, a browser). Inside, each
//! bridge listens on 1 Unix socket per port (`<port>-<id>` in the port block's dir) and connects
//! to `localhost:PORT` there; outside, the host listens on `localhost:PORT` and connects to the
//! newest live socket of that port (several agents of 1 thread, its sub-threads: 1 port block).

use std::net::{TcpListener, TcpStream};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::time::Duration;

use super::proxy::{relay, serve, splice};

/// A port taken on the host (a setup script's service): tried again after this.
const BUSY_RETRY: Duration = Duration::from_secs(10);

/// The ports FIRST.. (COUNT of them) of a port block, their sockets in DIR.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Publish {
    pub dir: PathBuf,
    pub first: u16,
    pub count: u16,
}

impl Publish {
    fn ports(&self) -> std::ops::Range<u16> {
        self.first..self.first.saturating_add(self.count)
    }

    /// Outside: the host's `localhost:PORT` of each port → the newest live socket of that port.
    pub(crate) fn serve_outside(&self) {
        for port in self.ports() {
            let dir = self.dir.clone();

            std::thread::spawn(move || serve_port(&dir, port));
        }
    }

    /// Inside (1 bridge): its own socket per port → `localhost:PORT` in the sandbox's network.
    pub(crate) fn serve_inside(&self) {
        let id = crate::engine::new_id();

        let listeners = self.ports().filter_map(|port| {
            let socket = self.dir.join(format!("{port}-{id}"));

            Some((port, UnixListener::bind(&socket).ok()?))
        });

        for (port, listener) in listeners {
            serve(listener, move |conn| answer(conn, port));
        }
    }

    /// The bridge's arguments of this publish.
    pub(crate) fn args(&self) -> [String; 4] {
        [
            "--publish".into(),
            self.dir.display().to_string(),
            self.first.to_string(),
            self.count.to_string(),
        ]
    }

    /// A publish from the bridge's ARGS (`--publish <dir> <first> <count>`). None: 0 such args.
    pub(crate) fn parse(args: &[String]) -> Option<Publish> {
        match args {
            [flag, dir, first, count] if flag == "--publish" => Some(Publish {
                dir: PathBuf::from(dir),
                first: first.parse().ok()?,
                count: count.parse().ok()?,
            }),
            _ => None,
        }
    }
}

/// The host's `127.0.0.1:PORT` (once it is free) → the newest live socket of PORT in DIR.
fn serve_port(dir: &Path, port: u16) {
    let listener = bound(port);
    let dir = dir.to_path_buf();

    relay(listener, move || newest(&dir, port));
}

/// The host's `127.0.0.1:PORT`, once it is free.
fn bound(port: u16) -> TcpListener {
    loop {
        if let Ok(listener) = TcpListener::bind(("127.0.0.1", port)) {
            return listener;
        }

        std::thread::sleep(BUSY_RETRY);
    }
}

/// The newest socket of PORT in DIR that answers (an ended bridge's stays behind, refused).
fn newest(dir: &Path, port: u16) -> Option<UnixStream> {
    let prefix = format!("{port}-");
    let mut sockets: Vec<(std::time::SystemTime, PathBuf)> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|entry| entry.file_name().to_string_lossy().starts_with(&prefix))
        .filter_map(|entry| Some((entry.metadata().ok()?.modified().ok()?, entry.path())))
        .collect();

    sockets.sort_by_key(|(modified, _)| std::cmp::Reverse(*modified));
    sockets.into_iter().find_map(|(_, path)| acked(&path))
}

/// A connection to the bridge socket at PATH whose sandbox runs a server on its port (it sends
/// 1 byte when its `localhost:PORT` answered). A socket that refuses: an ended bridge's, gone.
fn acked(path: &Path) -> Option<UnixStream> {
    use std::io::Read;

    let Some(mut stream) = socket_only(path) else {
        let _ = std::fs::remove_file(path);

        return None;
    };

    let mut ack = [0_u8; 1];

    stream.set_read_timeout(Some(Duration::from_secs(2))).ok()?;
    stream.read_exact(&mut ack).ok()?;
    stream.set_read_timeout(None).ok()?;

    Some(stream)
}

/// Inside: CONN of the host → `localhost:PORT` here, after 1 byte that says it answered (the host
/// tries the next sandbox of the block else).
fn answer(mut conn: UnixStream, port: u16) {
    use std::io::Write;

    if let Some(server) = local(port)
        && conn.write_all(&[1]).is_ok()
    {
        splice(conn, server);
    }
}

/// A connection to the socket at PATH, never through a symlink: the agent writes the dir, a link
/// to the docker socket there would hand its page the owner's docker. Opened once without
/// following links, checked to be a socket, connected through that very file.
#[cfg(target_os = "linux")]
fn socket_only(path: &Path) -> Option<UnixStream> {
    use std::os::unix::ffi::OsStrExt;
    use std::os::unix::fs::FileTypeExt;

    let name = std::ffi::CString::new(path.as_os_str().as_bytes()).ok()?;

    // SAFETY: open(2) on a NUL-terminated path; the fd is owned and closed below
    let fd = unsafe { libc::open(name.as_ptr(), libc::O_PATH | libc::O_NOFOLLOW | libc::O_CLOEXEC) };

    if fd < 0 {
        return None;
    }

    // SAFETY: fd came from open above and nothing else owns it
    let file = unsafe { <std::fs::File as std::os::fd::FromRawFd>::from_raw_fd(fd) };
    let socket = file.metadata().ok()?.file_type().is_socket();

    socket
        .then(|| UnixStream::connect(format!("/proc/self/fd/{fd}")).ok())
        .flatten()
}

/// Published ports exist with bwrap only (Linux).
#[cfg(not(target_os = "linux"))]
fn socket_only(_path: &Path) -> Option<UnixStream> {
    None
}

/// `localhost:PORT` in the sandbox: IPv4, else IPv6 (a dev server on `[::1]` only).
fn local(port: u16) -> Option<TcpStream> {
    TcpStream::connect(("127.0.0.1", port))
        .or_else(|_| TcpStream::connect(("::1", port)))
        .ok()
}

#[cfg(test)]
#[path = "publish_tests.rs"]
mod tests;
