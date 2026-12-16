//! A file into a running editor: through Neovim's own client, through Flow's debug socket.

use std::io::{Read, Write};
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::time::{Duration, Instant};

use super::editors::{self, Editor};

/// How long an editor may take to open a file.
const WAIT: Duration = Duration::from_secs(3);
/// Flow's prompt: 1 as a client connects, 1 after its command ran.
const FLOW_PROMPT: &str = "flow> ";

/// FILE at LINE into the running EDITOR behind its socket, off the UI thread (one in a prompt
/// does not answer); a failure is the view's next toast, with the place (SHOWN) to open by hand.
/// False: EDITOR takes 0 file.
pub(crate) fn open(editor: &Editor, file: &Path, line: u32, shown: &str) -> bool {
    let (Some(socket), name) = (editor.socket.clone(), editor.name.clone()) else {
        return false;
    };

    let (file, open, shown) = (file.to_path_buf(), editor.open, shown.to_string());

    std::thread::spawn(move || {
        let done = if open == super::Open::Console {
            run_flow(&socket, &editors::navigate(&file, line))
        } else {
            run_remote(&editors::remote_open(&socket, &file, line))
        };

        if let Err(error) = done {
            *super::failed() = Some(format!("{name}: {error} · open {shown} in it"));
            crate::infra::bus::changed();
        }
    });

    true
}

fn no_answer() -> String {
    "0 answer in 3 s (a prompt open in it?)".into()
}

/// COMMAND to the Flow behind SOCKET; Err: why it was not taken.
fn run_flow(socket: &Path, command: &str) -> Result<(), String> {
    let started = Instant::now();

    // a Flow that just started listens a moment later
    let mut stream = loop {
        match UnixStream::connect(socket) {
            Ok(stream) => break stream,
            Err(error) if started.elapsed() > WAIT => return Err(error.to_string()),
            Err(_) => std::thread::sleep(Duration::from_millis(20)),
        }
    };

    stream
        .set_read_timeout(Some(WAIT))
        .and_then(|()| stream.write_all(command.as_bytes()))
        .map_err(|error| error.to_string())?;

    let (mut answer, mut chunk) = (Vec::new(), [0; 512]);

    loop {
        let read = stream.read(&mut chunk).map_err(|_| no_answer())?;
        if read == 0 {
            return Err("it closed".into());
        }

        answer.extend_from_slice(&chunk[..read]);

        let text = String::from_utf8_lossy(&answer);
        if text.matches(FLOW_PROMPT).count() < 2 {
            continue;
        }

        let said = text.replace(FLOW_PROMPT, "");

        return said
            .trim()
            .strip_prefix("error")
            .map_or(Ok(()), |error| Err(error.trim_start_matches([':', ' ']).to_string()));
    }
}

/// Neovim's client with ARGV; Err: what it printed.
fn run_remote(argv: &[String]) -> Result<(), String> {
    let mut child = std::process::Command::new(&argv[0])
        .args(&argv[1..])
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .map_err(|error| error.to_string())?;
    let deadline = Instant::now() + WAIT;

    let status = loop {
        if let Some(status) = child.try_wait().map_err(|error| error.to_string())? {
            break status;
        }

        if Instant::now() > deadline {
            child.kill().ok();
            child.wait().ok();
            return Err(no_answer());
        }

        std::thread::sleep(Duration::from_millis(20));
    };
    if status.success() {
        return Ok(());
    }

    let mut stderr = String::new();

    if let Some(mut pipe) = child.stderr.take() {
        pipe.read_to_string(&mut stderr).ok();
    }

    Err(stderr.trim().to_string())
}

#[cfg(test)]
#[path = "code_remote_tests.rs"]
mod tests;
