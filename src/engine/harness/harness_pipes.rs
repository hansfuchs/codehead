//! The pipes of a harness process: JSON lines in and out, the tail of its stderr.

use super::{BufRead, BufReader, Sender, Value};

/// JSON lines of READER → HANDLE until READER ends or HANDLE says stop (false). Bytes, not
/// text: a line with invalid UTF-8 is skipped, the reader goes on.
pub(crate) fn json_lines(reader: impl std::io::Read, mut handle: impl FnMut(Value) -> bool) {
    let mut buffered = BufReader::new(reader);
    let mut buf = Vec::new();

    loop {
        buf.clear();

        match buffered.read_until(b'\n', &mut buf) {
            Ok(0) | Err(_) => return,
            Ok(_) => {}
        }

        let Ok(value) = serde_json::from_slice::<Value>(&buf) else {
            continue;
        };

        if !handle(value) {
            return;
        }
    }
}

pub(crate) fn stderr_tail(stderr: std::process::ChildStderr) -> std::sync::Arc<std::sync::Mutex<Vec<String>>> {
    let tail = std::sync::Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
    let lines = tail.clone();

    std::thread::spawn(move || {
        // bytes: a non-UTF-8 line must not end the reader (a full pipe blocks the harness)
        let mut reader = BufReader::new(stderr);
        let mut buf = Vec::new();

        while matches!(reader.read_until(b'\n', &mut buf), Ok(count) if count > 0) {
            let line = String::from_utf8_lossy(&buf).trim_end_matches(['\n', '\r']).to_string();

            buf.clear();

            append_stderr_line(&lines, line);
        }
    });

    tail
}

/// TAIL once the stderr reader is done: stdout ends first, the last stderr lines (the real
/// error, mostly) come a moment later. Waits until 0 new line for 100 ms, 500 ms at most.
pub(crate) fn settle_tail(tail: &std::sync::Mutex<Vec<String>>) {
    let snapshot = || tail.lock().map_or_default(|lines| (lines.len(), lines.last().cloned()));
    let mut last = snapshot();

    for _ in 0..5 {
        std::thread::sleep(std::time::Duration::from_millis(100));
        let now = snapshot();

        if now == last {
            return;
        }

        last = now;
    }
}

fn append_stderr_line(lines: &std::sync::Arc<std::sync::Mutex<Vec<String>>>, line: String) {
    if let Ok(mut lines) = lines.lock() {
        lines.push(line);
        let count = lines.len();

        if count > 20 {
            lines.drain(..count - 20);
        }
    }
}

pub(crate) fn json_writer(mut stdin: std::process::ChildStdin) -> Sender<String> {
    use std::io::Write as _;
    let (sender, receiver) = std::sync::mpsc::channel::<String>();

    std::thread::spawn(move || {
        let _ = receiver.into_iter().try_for_each(|mut line| {
            line.push('\n');
            stdin.write_all(line.as_bytes()).and_then(|()| stdin.flush())
        });
    });

    sender
}
