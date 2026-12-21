//! A file into a running editor: through Neovim's own client, or typed into Helix.

use std::path::Path;
use std::time::Duration;

use super::editors::{self, Open};
use super::keyboard::DRAWN;
use super::session::Session;

/// How long an editor may take to open a file.
pub(super) const WAIT: Duration = Duration::from_secs(3);

/// FILE at LINE into SESSION's running editor, off the UI thread (one in a prompt does not
/// answer); a failure is the view's next toast, with the place (SHOWN) to open by hand.
/// False: the editor takes 0 file.
pub(crate) fn open(session: &Session, file: &Path, line: u32, shown: &str) -> bool {
    open_then(session, file, line, shown, || {})
}

/// The same, and THEN once the editor shows the file (or failed to).
pub(super) fn open_then(
    session: &Session,
    file: &Path,
    line: u32,
    shown: &str,
    then: impl FnOnce() + Send + 'static,
) -> bool {
    let (name, file, shown) = (session.editor.name.clone(), file.to_path_buf(), shown.to_string());

    let tell = move |done: Result<(), String>| {
        if let Err(error) = done {
            *super::failed() = Some(format!("{name}: {error} · open {shown} in it"));
            crate::infra::bus::changed();
        }

        then();
    };

    match (session.editor.open, &session.editor.socket) {
        (Open::Typed, _) if session.answers() => session.run(move |keyboard| {
            tell(keyboard.veiled(|| {
                let done = keyboard.open(&file, line);

                // its answer proves that Helix drew the file
                keyboard.here(WAIT);
                done
            }));
        }),
        (Open::Typed, _) => session.run(move |keyboard| tell(keyboard.open(&file, line))),
        (Open::Remote, Some(socket)) => {
            let expression = editors::open_expression(&file, line);
            let socket = socket.clone();

            std::thread::spawn(move || {
                let done = evaluate(&socket, &expression, WAIT).map(drop);

                // the answer and the screen come on 2 ways
                std::thread::sleep(DRAWN);
                tell(done);
            });
        }
        _ => return false,
    }

    true
}

/// EXPRESSION in the Neovim behind SOCKET: what it gave; Err: what its client printed, or 0
/// answer within LIMIT (it waits for a key).
pub(super) fn evaluate(socket: &Path, expression: &str, limit: Duration) -> Result<String, String> {
    let mut client = std::process::Command::new("nvim");

    // a read-only state dir (a sandbox) makes the client write nvim.log into the current dir
    client.env("NVIM_LOG_FILE", "/dev/null");
    client.arg("--server").arg(socket).args(["--remote-expr", expression]);
    crate::infra::process::run(client, None, limit)?.text("a prompt open in it?", limit)
}

#[cfg(test)]
#[path = "code_remote_tests.rs"]
mod tests;
