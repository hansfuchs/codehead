//! The JSON-RPC transport the ACP and Codex harness drivers share: a stdout reader and a setup watchdog.

use std::process::ChildStdout;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde_json::Value;

use super::harness::Out;
use super::store::Kind;

/// The tail of a harness's stderr lines (`harness::stderr_tail`).
pub(crate) type Tail = Arc<Mutex<Vec<String>>>;

/// 1 protocol's state behind the transport.
pub(crate) trait Protocol: Send + 'static {
    /// The error prefix: `acp`, `codex`.
    const NAME: &'static str;
    /// What the setup gives: `session`, `thread`.
    const SETUP: &'static str;

    /// 1 message of the harness. Err: it broke the protocol.
    fn incoming(&mut self, value: &Value) -> Result<(), String>;
    /// The setup gave its session (or thread).
    fn set_up(&self) -> bool;
    /// The flag `exit` sets: true once the session ended.
    fn dead(&mut self) -> &mut bool;
    /// The harness's process id.
    fn pid(&self) -> u32;
    fn out(&self, output: Out);
    /// The messages waiting for the turn (`pump` sends the next one).
    fn queue(&mut self) -> &mut std::collections::VecDeque<String>;
    /// Send the next waiting message when the harness can take one.
    fn pump(&mut self) -> Result<(), String>;

    /// End the session once: the stderr tail, then WHY. The host kills the process.
    fn exit(&mut self, stderr: &Mutex<Vec<String>>, why: &str) {
        if std::mem::replace(self.dead(), true) {
            return;
        }

        let err = exit_text(stderr, why);

        self.out(Out::Exit { pid: self.pid(), err });
    }
}

/// TEXT into the queue of STATE, sent when the harness can take it.
pub(crate) fn prompt<P: Protocol>(state: &Mutex<P>, text: &str) -> Result<(), String> {
    let mut state = state.lock().map_err(|error| error.to_string())?;

    state.queue().push_back(text.to_string());
    state.pump()
}

/// A stop drops the waiting messages. With 0 turn running (BUSY false) their turn ends here: the harness never saw them.
pub(crate) fn drop_queue<P: Protocol>(state: &mut P, busy: bool) {
    let waited = !state.queue().is_empty();

    state.queue().clear();

    if waited && !busy {
        state.out(Out::Event(Kind::TurnEnd {
            cost: 0.0,
            input: 0,
            output: 0,
            cache_read: 0,
            cache_write: 0,
            ctx: 0,
            window: 0,
            ms: 0,
            error: Some("stopped before its turn".into()),
        }));
    }
}

/// Time for `initialize` and the request after it to give a session (or thread).
const SETUP_TIMEOUT: Duration = Duration::from_secs(120);

/// Runs the protocol of STATE, its `initialize` request SENT: STDOUT is read here from now on.
pub(crate) fn start<P: Protocol>(
    state: P,
    sent: Result<(), String>,
    stdout: ChildStdout,
    stderr: Tail,
) -> Arc<Mutex<P>> {
    if let Err(error) = sent {
        state.out(Out::Event(Kind::Error {
            message: format!("{}: {error}", P::NAME),
        }));
    }

    let state = Arc::new(Mutex::new(state));

    read(&state, stdout, stderr.clone());
    watch_setup(&state, stderr, SETUP_TIMEOUT);

    state
}

/// Read STDOUT into STATE until it closes, then end the session (its last stderr lines first).
fn read<P: Protocol>(state: &Arc<Mutex<P>>, stdout: ChildStdout, stderr: Tail) {
    let state = state.clone();

    std::thread::spawn(move || {
        crate::engine::harness::json_lines(stdout, |value| receive(&state, &value, &stderr));

        // the last stderr lines first (the crash's reason)
        crate::engine::harness::settle_tail(&stderr);

        if let Ok(mut state) = state.lock() {
            state.exit(&stderr, "");
        }
    });
}

/// End STATE's session when it has 0 session after TIMEOUT.
fn watch_setup<P: Protocol>(state: &Arc<Mutex<P>>, stderr: Tail, timeout: Duration) {
    let state = state.clone();

    std::thread::spawn(move || {
        let start = Instant::now();
        let waiting = || state.lock().is_ok_and(|mut state| !state.set_up() && !*state.dead());

        while start.elapsed() < timeout && waiting() {
            std::thread::sleep(Duration::from_millis(250));
        }

        if let Ok(mut state) = state.lock()
            && !state.set_up()
            && !*state.dead()
        {
            state.exit(
                &stderr,
                &format!("{}: 0 {} after {}s", P::NAME, P::SETUP, timeout.as_secs()),
            );
        }
    });
}

/// 1 message into STATE. False: stop reading (the setup broke).
fn receive<P: Protocol>(state: &Mutex<P>, value: &Value, stderr: &Mutex<Vec<String>>) -> bool {
    let Ok(mut state) = state.lock() else { return false };
    let Err(error) = state.incoming(value) else { return true };
    let message = format!("{}: {error}", P::NAME);

    // before the setup: a broken session; after it: 1 error in the log
    if !state.set_up() {
        state.exit(stderr, &message);
        return false;
    }

    state.out(Out::Event(Kind::Error { message }));

    true
}

/// A harness's exit text: its stderr tail, then WHY on a line of its own.
pub(super) fn exit_text(stderr: &std::sync::Mutex<Vec<String>>, why: &str) -> String {
    let tail = stderr.lock().map_or_default(|lines| lines.join("\n"));

    match (tail.is_empty(), why.is_empty()) {
        (_, true) => tail,
        (true, false) => why.to_string(),
        (false, false) => format!("{tail}\n{why}"),
    }
}

/// The error's message, then the server's own (`data.message`, e.g. the model API's 400).
pub(super) fn error_text(error: &Value) -> String {
    let msg = error["message"].as_str().unwrap_or("error").to_string();
    let data = error["data"]["message"]
        .as_str()
        .or_else(|| error["data"].as_str())
        .unwrap_or_default();

    // `data.message` may hold the API's error JSON: its `error.message`
    let inner = serde_json::from_str::<Value>(data)
        .ok()
        .and_then(|value| value["error"]["message"].as_str().map(String::from))
        .unwrap_or_else(|| data.to_string());

    if inner.is_empty() || inner == msg {
        msg
    } else {
        format!("{msg}: {inner}")
    }
}

#[cfg(test)]
#[path = "rpc_transport_tests.rs"]
mod tests;
