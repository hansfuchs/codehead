//! codehead's Docker API proxy for sandboxes: the daemon's socket stays hidden, a container there is root on the host.

mod create;
mod mounts;
mod routes;

pub(crate) use mounts::Guard;

use std::io::{BufReader, Read, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use routes::Route;

use super::http::{Head, copy_body, read_body, refusal};
use super::proxy::{Duplex, read_head, serve as serve_each, splice};

/// The Docker proxy of a sandbox: its socket, the CLI's config dir (0 login of the owner's).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Docker {
    pub socket: PathBuf,
    pub config: PathBuf,
}

/// The env of a sandboxed process that reaches DOCKER: its socket, its config.
pub(crate) fn set_env(command: &mut std::process::Command, docker: &Docker) {
    command
        .env("DOCKER_HOST", format!("unix://{}", docker.socket.display()))
        .env("DOCKER_CONFIG", &docker.config)
        // testcontainers' reaper mounts the daemon's socket: 0 socket bind passes the proxy
        .env("TESTCONTAINERS_RYUK_DISABLED", "true");

    // a context or TLS setting of the owner's would win over DOCKER_HOST, or fail
    for key in ["DOCKER_CONTEXT", "DOCKER_TLS_VERIFY", "DOCKER_CERT_PATH"] {
        command.env_remove(key);
    }
}

/// Max. wait for a body the proxy checks.
const BODY_WAIT: std::time::Duration = std::time::Duration::from_secs(30);

/// The proxy at SOCKET (an old socket file goes first) to the daemon at UPSTREAM, in its own thread.
pub(crate) fn serve(socket: &Path, upstream: PathBuf, guard: Guard) -> std::io::Result<()> {
    let _ = std::fs::remove_file(socket);
    let listener = UnixListener::bind(socket)?;

    serve_each(listener, move |conn| handle(conn, &upstream, &guard));
    Ok(())
}

/// 1 client connection: its request checked, then sent to the daemon at UPSTREAM.
fn handle(mut client: UnixStream, upstream: &Path, guard: &Guard) {
    let Some((bytes, rest)) = read_head(&mut client) else {
        return;
    };

    let _ = client.set_read_timeout(None);

    let Some(head) = Head::parse(&bytes).filter(|head| head.target.starts_with('/')) else {
        let _ = client.write_all(&refusal(400, "0 request line"));

        return;
    };

    // the bytes past the head, then the connection
    let Ok(more) = client.duplicate() else { return };
    let mut reader = BufReader::new(std::io::Cursor::new(rest).chain(more));
    let route = routes::route(&head.method, head.path());

    // a checked body is read and checked before the daemon hears of the call
    let body = match &route {
        Route::Refuse(why) => Err(why.clone()),
        Route::Create | Route::Exec | Route::Volume | Route::Update => {
            checked(&head, &route, &mut reader, &client, guard).map(Some)
        }
        // an old API takes a whole HostConfig here: 0 body goes on
        Route::Start(id) => read_body(&head, &mut reader)
            .and_then(|_| sources(upstream, id, guard))
            .map(|()| Some(Vec::new())),
        Route::Build => create::build(&head).map(|()| None),
        Route::Pass | Route::Hijack => Ok(None),
    };

    let body = match body {
        Ok(body) => body,
        Err(why) => {
            let _ = client.write_all(&refusal(403, &why));

            return;
        }
    };

    let Ok(mut daemon) = UnixStream::connect(upstream) else {
        let text = format!("0 Docker daemon at {} (not running?)", upstream.display());
        let _ = client.write_all(&refusal(502, &text));

        return;
    };

    if route == Route::Hijack {
        let _ = hijack((&bytes, &head), reader, client, daemon);

        return;
    }

    let sent = match body {
        Some(body) => send(&mut daemon, &head, &body),
        None => daemon
            .write_all(&head.bytes(None))
            .and_then(|()| copy_body(&head, &mut reader, &mut daemon)),
    };

    if sent.is_ok() {
        answer(client, daemon);
    }
}

/// The bytes past the client's head, then its connection.
type Rest = BufReader<std::io::Chain<std::io::Cursor<Vec<u8>>, UnixStream>>;

/// HEAD (raw: BYTES) and its body to DAEMON, then bytes both ways once the daemon left HTTP. Another answer (a 404)
/// ends the call: the connection would take a 2nd request that nobody checked.
fn hijack(
    (bytes, head): (&[u8], &Head),
    mut rest: Rest,
    mut client: UnixStream,
    mut daemon: UnixStream,
) -> std::io::Result<()> {
    daemon.write_all(bytes)?;
    copy_body(head, &mut rest, &mut daemon)?;

    let Some((answer, more)) = read_head(&mut daemon) else {
        return Ok(());
    };

    daemon.set_read_timeout(None)?;
    client.write_all(&answer)?;

    let Some((code, answer)) = Head::answer(&answer) else {
        return Ok(());
    };

    let raw = answer
        .header("content-type")
        .is_some_and(|kind| kind.contains("raw-stream") || kind.contains("multiplexed-stream"));

    if code != 101 && !(code == 200 && raw) {
        copy_body(&answer, &mut BufReader::new(more.chain(daemon)), &mut client)?;

        return client.shutdown(std::net::Shutdown::Both);
    }

    client.write_all(&more)?;

    // what the client sent early, held back until here
    let mut early = rest.buffer().to_vec();
    let (cursor, _) = rest.into_inner().into_inner();

    early.extend(
        cursor
            .get_ref()
            .iter()
            .skip(usize::try_from(cursor.position()).unwrap_or(usize::MAX)),
    );
    daemon.write_all(&early)?;
    splice(client, daemon);

    Ok(())
}

/// The bind sources of container ID at the daemon (UPSTREAM) are what they were when it was made. Err: why refused.
fn sources(upstream: &Path, id: &str, guard: &Guard) -> Result<(), String> {
    let failed = |error: std::io::Error| format!("container {id}: {error}");
    let mut daemon = UnixStream::connect(upstream).map_err(failed)?;
    let _ = daemon.set_read_timeout(Some(BODY_WAIT));
    let mut reply = Vec::new();

    // HTTP/1.0: 0 chunked reply
    daemon
        .write_all(format!("GET /containers/{id}/json HTTP/1.0\r\nHost: docker\r\n\r\n").as_bytes())
        .and_then(|()| daemon.read_to_end(&mut reply))
        .map_err(failed)?;

    let split = reply
        .windows(4)
        .position(|window| window == b"\r\n\r\n")
        .map_or(reply.len(), |end| end + 4);
    let (head, body) = reply.split_at(split);

    match Head::answer(head) {
        // 0 such container: the daemon says so itself
        Some((404, _)) => Ok(()),
        Some((200, _)) => {
            let value: serde_json::Value =
                serde_json::from_slice(body).map_err(|error| format!("container {id}: {error}"))?;

            guard.unmoved(&value["Mounts"])
        }
        _ => Err(format!("container {id}: 0 inspection")),
    }
}

/// The body of HEAD from READER, checked per ROUTE and rewritten. Err: why refused.
fn checked(
    head: &Head,
    route: &Route,
    reader: &mut impl Read,
    client: &UnixStream,
    guard: &Guard,
) -> Result<Vec<u8>, String> {
    let _ = client.set_read_timeout(Some(BODY_WAIT));
    let body = read_body(head, reader);

    let _ = client.set_read_timeout(None);

    let body = body?;

    let mut value: serde_json::Value = if body.is_empty() {
        serde_json::json!({})
    } else {
        serde_json::from_slice(&body).map_err(|error| format!("body: {error}"))?
    };

    match route {
        Route::Create => create::container(&mut value, guard)?,
        Route::Exec => create::exec(&value)?,
        Route::Update => create::update(&value)?,
        _ => create::volume(&value)?,
    }

    Ok(value.to_string().into_bytes())
}

/// HEAD with BODY to DAEMON.
fn send(daemon: &mut UnixStream, head: &Head, body: &[u8]) -> std::io::Result<()> {
    daemon.write_all(&head.bytes(Some(body.len())))?;
    daemon.write_all(body)
}

/// The daemon's reply to CLIENT. A client that sends more or hangs up ends the call: 0 byte of it reaches the daemon.
fn answer(client: UnixStream, mut daemon: UnixStream) {
    let (Ok(mut client_side), Ok(daemon_side)) = (client.duplicate(), daemon.duplicate()) else {
        return;
    };

    let hangup = std::thread::spawn(move || {
        let _ = client_side.read(&mut [0_u8; 1]);
        let _ = daemon_side.shutdown(std::net::Shutdown::Both);
    });

    let mut writer = client;
    let _ = std::io::copy(&mut daemon, &mut writer);
    let _ = writer.shutdown(std::net::Shutdown::Both);
    let _ = hangup.join();
}

/// The owner's Docker socket: $`DOCKER_HOST`, the current context's, the usual paths. Found once. None: 0 Docker here.
pub(crate) fn upstream() -> Option<PathBuf> {
    static UPSTREAM: OnceLock<Option<PathBuf>> = OnceLock::new();

    UPSTREAM.get_or_init(find_upstream).clone()
}

fn find_upstream() -> Option<PathBuf> {
    let unix = |text: &str| text.trim().strip_prefix("unix://").map(PathBuf::from);

    // a TCP or SSH daemon: 0 proxy (its own login)
    if let Some(host) = std::env::var("DOCKER_HOST").ok().filter(|text| !text.is_empty()) {
        return unix(&host);
    }

    let home = crate::infra::config::home();
    let docker = crate::infra::paths::which("docker");

    let context = docker.as_ref().and_then(|docker| {
        let output = std::process::Command::new(docker)
            .args(["context", "inspect", "--format", "{{.Endpoints.docker.Host}}"])
            .stdin(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .output()
            .ok()?;

        unix(&String::from_utf8_lossy(&output.stdout))
    });

    let runtime = std::env::var_os("XDG_RUNTIME_DIR").map(|dir| PathBuf::from(dir).join("docker.sock"));
    let usual = [
        home.join(".docker/run/docker.sock"),
        PathBuf::from("/var/run/docker.sock"),
    ];
    let found = context
        .clone()
        .into_iter()
        .chain(usual.iter().cloned())
        .chain(runtime)
        .find(|path| path.exists());

    // the CLI is there, its daemon not yet running: the proxy says so per call
    found
        .or(context)
        .or_else(|| docker.map(|_| usual[usize::from(!cfg!(target_os = "macos"))].clone()))
}

/// The CLI's config dir DIR for the sandbox: 0 login, the plugins (`compose`, `buildx`) found.
pub(crate) fn write_config(dir: &Path) -> std::io::Result<()> {
    let home = crate::infra::config::home();
    let plugins: Vec<PathBuf> = [
        home.join(".docker/cli-plugins"),
        PathBuf::from("/Applications/Docker.app/Contents/Resources/cli-plugins"),
        PathBuf::from("/usr/local/lib/docker/cli-plugins"),
        PathBuf::from("/usr/libexec/docker/cli-plugins"),
        PathBuf::from("/opt/homebrew/lib/docker/cli-plugins"),
    ]
    .into_iter()
    .filter(|dir| dir.is_dir())
    .collect();

    let text = serde_json::json!({ "cliPluginsExtraDirs": plugins }).to_string();
    let file = dir.join("config.json");

    std::fs::create_dir_all(dir)?;

    if std::fs::read_to_string(&file).ok().as_deref() != Some(text.as_str()) {
        std::fs::write(&file, text)?;
    }

    Ok(())
}

#[cfg(test)]
#[path = "docker_tests.rs"]
mod tests;
