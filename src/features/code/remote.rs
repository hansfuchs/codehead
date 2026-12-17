//! A file into a running editor: through Neovim's own client, or typed into Helix.

use std::io::Read;
use std::path::Path;
use std::time::{Duration, Instant};

use super::editors::{self, Open};
use super::session::Session;

/// How long an editor may take to open a file.
pub(super) const WAIT: Duration = Duration::from_secs(3);

/// FILE at LINE into SESSION's running editor, off the UI thread (one in a prompt does not
/// answer); a failure is the view's next toast, with the place (SHOWN) to open by hand.
/// False: the editor takes 0 file.
pub(crate) fn open(session: &Session, file: &Path, line: u32, shown: &str) -> bool {
    let (name, file, shown) = (session.editor.name.clone(), file.to_path_buf(), shown.to_string());

    let job: Box<dyn FnOnce() -> Result<(), String> + Send> = match (session.editor.open, &session.editor.socket) {
        (Open::Typed, _) => {
            let keyboard = session.keyboard();

            Box::new(move || keyboard.open(&file, line))
        }
        (Open::Remote, Some(socket)) => {
            let argv = editors::remote_open(socket, &file, line);

            Box::new(move || run_remote(&argv))
        }
        _ => return false,
    };

    std::thread::spawn(move || {
        if let Err(error) = job() {
            *super::failed() = Some(format!("{name}: {error} · open {shown} in it"));
            crate::infra::bus::changed();
        }
    });

    true
}

fn no_answer() -> String {
    "0 answer in 3 s (a prompt open in it?)".into()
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
