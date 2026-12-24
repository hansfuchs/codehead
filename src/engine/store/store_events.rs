use serde::{Deserialize, Serialize};

use super::{Kind, PathBuf, Read, Seek, SeekFrom, Write, events_path, now_ms};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct Event {
    /// Milliseconds since the epoch.
    pub ts: u64,
    /// The agent the event is about (None: the owner or the thread).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent: Option<String>,
    #[serde(flatten)]
    pub kind: Kind,
}

impl Event {
    pub(crate) fn new(agent: Option<&str>, kind: Kind) -> Event {
        Event {
            ts: now_ms(),
            agent: agent.map(String::from),
            kind,
        }
    }
}

/// Reads new events of a thread from a byte offset. A line without its `\n` yet waits.
pub(crate) struct Tail {
    path: PathBuf,
    offset: u64,
    partial: Vec<u8>,
}

/// Append EVENT to thread ID's log: 1 `write` per line (`O_APPEND`: lines never interleave).
pub(crate) fn append(id: &str, event: &Event) -> Result<(), String> {
    let path = events_path(id);
    let mut line = serde_json::to_vec(event).map_err(|error| error.to_string())?;

    line.push(b'\n');
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .read(true)
        .open(&path)
        .map_err(|error| format!("{}: {error}", path.display()))?;

    if ends_cut(&mut file) {
        line.insert(0, b'\n');
    }

    file.write_all(&line)
        .map_err(|error| format!("{}: {error}", path.display()))
}

/// FILE's last line has 0 `\n`: its write was cut (a full disk, a killed host). The next line must not join it.
fn ends_cut(file: &mut std::fs::File) -> bool {
    use std::io::{Read, Seek, SeekFrom};

    let mut last = *b"\n";

    file.seek(SeekFrom::End(-1)).is_ok() && file.read_exact(&mut last).is_ok() && last != *b"\n"
}

/// A file's size, mtime and inode: the same stamp means the same bytes, as an atomic write is a new inode.
pub(crate) type FileStamp = (u64, Option<std::time::SystemTime>, u64);

/// Per file: its stamp at the last read, the value read from it.
pub(crate) type FileMemo<T> = std::sync::Mutex<std::collections::HashMap<PathBuf, (FileStamp, T)>>;

/// READ of the file at PATH, once per file content: the same stamp gives MEMO's value. None: 0 file.
pub(crate) fn memo_of_file<T: Clone>(
    memo: &FileMemo<T>,
    path: PathBuf,
    read: impl FnOnce(&std::path::Path, u64) -> T,
) -> Option<T> {
    use std::os::unix::fs::MetadataExt;
    let meta = std::fs::metadata(&path).ok()?;
    let stamp = (meta.len(), meta.modified().ok(), meta.ino());

    let cached = memo.lock().ok().and_then(|memo| {
        memo.get(&path)
            .and_then(|(was, value)| (*was == stamp).then(|| value.clone()))
    });
    if cached.is_some() {
        return cached;
    }

    let value = read(&path, meta.len());

    if let Ok(mut memo) = memo.lock() {
        memo.insert(path, (stamp, value.clone()));
    }

    Some(value)
}

/// `memo_of_file` of thread ID's log.
pub(crate) fn memo_of_log<T: Clone>(
    memo: &FileMemo<T>,
    id: &str,
    read: impl FnOnce(&std::path::Path, u64) -> T,
) -> Option<T> {
    memo_of_file(memo, events_path(id), read)
}

/// The events in the last BYTES of thread ID's log (a cut 1st line left out).
pub(crate) fn events_tail(id: &str, bytes: u64) -> Vec<Event> {
    tail_bytes(id, bytes)
        .split(|&byte| byte == b'\n')
        .filter(|line| !line.is_empty())
        .filter_map(|line| serde_json::from_slice(line).ok())
        .collect()
}

/// The last BYTES of thread ID's log, whole lines only (a cut 1st line left out).
pub(crate) fn tail_bytes(id: &str, bytes: u64) -> Vec<u8> {
    let Ok(mut file) = std::fs::File::open(events_path(id)) else {
        return Vec::new();
    };

    let len = file.metadata().map_or(0, |metadata| metadata.len());
    let from = len.saturating_sub(bytes);
    if file.seek(SeekFrom::Start(from)).is_err() {
        return Vec::new();
    }

    let mut buf = Vec::new();
    if file.read_to_end(&mut buf).is_err() {
        return Vec::new();
    }

    if from == 0 {
        return buf;
    }

    buf.iter()
        .position(|&byte| byte == b'\n')
        .map_or_else(Vec::new, |i| buf.split_off(i + 1))
}

/// The `kind` of a log LINE without a parse, which costs ms per log: the 1st `"kind":"…"` of the line is its tag.
pub(crate) fn kind_of_line(line: &[u8]) -> Option<&str> {
    const TAG: &[u8] = b"\"kind\":\"";

    let at = line.windows(TAG.len()).position(|window| window == TAG)? + TAG.len();
    let rest = &line[at..];
    let end = rest.iter().position(|&byte| byte == b'"')?;

    std::str::from_utf8(&rest[..end]).ok()
}

/// Every event of thread ID.
pub(crate) fn events(id: &str) -> Vec<Event> {
    let mut tail = Tail::new(id);

    tail.read()
}
impl Tail {
    pub(crate) fn new(id: &str) -> Tail {
        Tail {
            path: events_path(id),
            offset: 0,
            partial: Vec::new(),
        }
    }
    /// A tail from the last BYTES of the log, and the start of the 1st whole line it reads.
    pub(crate) fn from_end(id: &str, bytes: u64) -> (Tail, u64) {
        let path = events_path(id);
        let len = std::fs::metadata(&path).map_or(0, |metadata| metadata.len());
        if len <= bytes {
            return (
                Tail {
                    path,
                    offset: 0,
                    partial: Vec::new(),
                },
                0,
            );
        }

        let from = len - bytes;

        // the line cut at FROM: its rest skipped
        let mut start = from;

        if let Ok(mut file) = std::fs::File::open(&path)
            && file.seek(SeekFrom::Start(from - 1)).is_ok()
        {
            let cut = Vec::new();

            skip_partial_line(from, &mut start, cut, file);
        }

        (
            Tail {
                path,
                offset: start,
                partial: Vec::new(),
            },
            start,
        )
    }
}

fn skip_partial_line(from: u64, start: &mut u64, mut cut: Vec<u8>, file: std::fs::File) {
    if std::io::BufRead::read_until(&mut std::io::BufReader::new(file), b'\n', &mut cut).is_ok() {
        *start = from - 1 + cut.len() as u64;
    }
}
/// The events of thread ID's log before byte END (the part a `Tail::from_end` skipped).
pub(crate) fn head(id: &str, end: u64) -> Vec<Event> {
    let Ok(mut file) = std::fs::File::open(events_path(id)) else {
        return Vec::new();
    };

    let mut buf = vec![0u8; end as usize];
    if file.read_exact(&mut buf).is_err() {
        return Vec::new();
    }

    buf.split(|&byte| byte == b'\n')
        .filter(|line| !line.is_empty())
        .filter_map(|line| serde_json::from_slice(line).ok())
        .collect()
}
impl Tail {
    /// The byte up to which the log was read: a log now shorter was rewritten.
    pub(crate) fn offset(&self) -> u64 {
        self.offset
    }

    /// Events written since the last read.
    pub(crate) fn read(&mut self) -> Vec<Event> {
        let Ok(mut file) = std::fs::File::open(&self.path) else {
            return Vec::new();
        };
        if file.seek(SeekFrom::Start(self.offset)).is_err() {
            return Vec::new();
        }

        let mut buf = Vec::new();
        if file.read_to_end(&mut buf).is_err() {
            return Vec::new();
        }

        self.offset += buf.len() as u64;
        self.partial.extend_from_slice(&buf);

        let Some(end) = self.partial.iter().rposition(|&byte| byte == b'\n') else {
            return Vec::new();
        };

        let rest = self.partial.split_off(end + 1);
        let done = std::mem::replace(&mut self.partial, rest);

        done.split(|&byte| byte == b'\n')
            .filter(|line| !line.is_empty())
            .filter_map(|line| serde_json::from_slice(line).ok())
            .collect()
    }
}

#[cfg(test)]
#[path = "store_memo_tests.rs"]
mod memo_tests;
