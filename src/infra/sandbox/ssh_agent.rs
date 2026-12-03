//! codehead's SSH agent proxy for sandboxes. The owner's agent socket stays hidden (its keys log
//! in to each host the owner reaches, sign commits as the owner); the sandbox gets a socket of its
//! own (`SSH_AUTH_SOCK`) in the thread's host. It lists the keys and signs a file signature
//! (`ssh-keygen -Y sign`) in a namespace other than git's or file's: a local CI receipt. 0 login
//! (an SSH session's signature), 0 key added or removed: the agent answers those with a failure.

use std::io::{Read, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use super::proxy::serve as serve_each;

const FAILURE: u8 = 5;
const REQUEST_IDENTITIES: u8 = 11;
const SIGN_REQUEST: u8 = 13;

/// Max. bytes of 1 message: a sign request holds a key and a hash, never more.
const MESSAGE_MAX: usize = 256 * 1024;

/// The data of a file signature (`PROTOCOL.sshsig`) starts with these bytes, then its namespace.
const SSHSIG: &[u8] = b"SSHSIG";

/// Namespaces the sandbox never signs in: commits and tags (`git`), any file (`file`).
const REFUSED_NAMESPACES: [&str; 2] = ["git", "file"];

/// The proxy at SOCKET (an old socket file goes first) to the agent at UPSTREAM, in its own
/// thread.
pub(crate) fn serve(socket: &Path, upstream: PathBuf) -> std::io::Result<()> {
    let _ = std::fs::remove_file(socket);
    let listener = UnixListener::bind(socket)?;

    serve_each(listener, move |conn| handle(conn, &upstream));
    Ok(())
}

/// 1 client connection: each message checked, a refused one answered with a failure.
fn handle(mut client: UnixStream, upstream: &Path) {
    let mut agent: Option<UnixStream> = None;

    while let Some(message) = read_message(&mut client) {
        let reply = match allowed(&message) {
            Ok(()) => relayed(&mut agent, upstream, &message),
            Err(_) => None,
        };

        if write_message(&mut client, &reply.unwrap_or_else(|| vec![FAILURE])).is_err() {
            return;
        }
    }
}

/// MESSAGE goes to the agent: a key list, a file signature outside the refused namespaces.
/// Err: why not.
pub(crate) fn allowed(message: &[u8]) -> Result<(), String> {
    match message.split_first() {
        Some((&REQUEST_IDENTITIES, [])) => Ok(()),
        Some((&SIGN_REQUEST, body)) => match namespace(body) {
            Some(name) if REFUSED_NAMESPACES.contains(&name) => Err(format!("0 signature in namespace {name}")),
            Some(_) => Ok(()),
            None => Err("0 signature but a file's (ssh-keygen -Y sign)".to_string()),
        },
        _ => Err("only a key list or a file signature".to_string()),
    }
}

/// The namespace of a sign request's BODY (key, data, flags) when its data is a file signature.
fn namespace(body: &[u8]) -> Option<&str> {
    let (_, rest) = string(body)?;
    let (data, flags) = string(rest)?;

    if flags.len() != 4 {
        return None;
    }

    let (name, _) = string(data.strip_prefix(SSHSIG)?)?;

    std::str::from_utf8(name).ok()
}

/// An SSH `string` at the start of BYTES (length, then bytes): it and the bytes after it.
fn string(bytes: &[u8]) -> Option<(&[u8], &[u8])> {
    let (length, rest) = bytes.split_first_chunk::<4>()?;
    let length = usize::try_from(u32::from_be_bytes(*length)).ok()?;

    (rest.len() >= length).then(|| rest.split_at(length))
}

/// MESSAGE to the agent at UPSTREAM (AGENT: its connection, opened once), its reply back.
fn relayed(agent: &mut Option<UnixStream>, upstream: &Path, message: &[u8]) -> Option<Vec<u8>> {
    if agent.is_none() {
        *agent = UnixStream::connect(upstream).ok();
    }

    let conn = agent.as_mut()?;
    let reply = write_message(conn, message).ok().and_then(|()| read_message(conn));

    if reply.is_none() {
        *agent = None;
    }

    reply
}

/// 1 message from STREAM: its length, then its bytes. None: the stream ended or broke the frame.
fn read_message(stream: &mut impl Read) -> Option<Vec<u8>> {
    let mut length = [0_u8; 4];

    stream.read_exact(&mut length).ok()?;

    let length = usize::try_from(u32::from_be_bytes(length)).ok()?;

    if length == 0 || length > MESSAGE_MAX {
        return None;
    }

    let mut message = vec![0_u8; length];

    stream.read_exact(&mut message).ok()?;

    Some(message)
}

fn write_message(stream: &mut impl Write, message: &[u8]) -> std::io::Result<()> {
    let length = u32::try_from(message.len()).map_err(std::io::Error::other)?;

    stream.write_all(&length.to_be_bytes())?;
    stream.write_all(message)
}

/// The owner's agent: ssh's `IdentityAgent` for github.com (1Password, Secretive), else
/// $`SSH_AUTH_SOCK`. Found once. None: 0 agent here.
pub(crate) fn upstream() -> Option<PathBuf> {
    static UPSTREAM: OnceLock<Option<PathBuf>> = OnceLock::new();

    UPSTREAM.get_or_init(find_upstream).clone()
}

fn find_upstream() -> Option<PathBuf> {
    let from_env = std::env::var_os("SSH_AUTH_SOCK")
        .filter(|path| !path.is_empty())
        .map(PathBuf::from);

    configured().or(from_env).filter(|path| path.exists())
}

/// ssh's `IdentityAgent` for github.com, as `ssh -G` resolves its config.
fn configured() -> Option<PathBuf> {
    let output = std::process::Command::new("ssh")
        .args(["-G", "github.com"])
        .stdin(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .output()
        .ok()?;

    identity_agent(&String::from_utf8_lossy(&output.stdout), &crate::infra::config::home())
}

/// The agent socket `ssh -G` names in TEXT (`~` as HOME). None: 0 such line, `none`, or
/// `SSH_AUTH_SOCK` (the env's).
pub(crate) fn identity_agent(text: &str, home: &Path) -> Option<PathBuf> {
    let value = text.lines().find_map(|line| line.strip_prefix("identityagent "))?;
    let value = value.trim().trim_matches('"');

    if matches!(value, "" | "none" | "SSH_AUTH_SOCK" | "$SSH_AUTH_SOCK") {
        return None;
    }

    Some(
        value
            .strip_prefix("~/")
            .map_or_else(|| PathBuf::from(value), |rest| home.join(rest)),
    )
}

#[cfg(test)]
#[path = "ssh_agent_tests.rs"]
mod tests;
