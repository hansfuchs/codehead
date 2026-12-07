//! Where a watch's output is: its harness's task output, the file its command follows or writes.
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

use super::shell_words::{Token, tokens};

/// The end of a file: TEXT (whole lines), of a file of SIZE bytes.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Tail {
    pub text: String,
    pub size: u64,
}

/// The last MAX bytes of the file at PATH, from its 1st whole line on. None: 0 regular file
/// (never a pipe or a device: a read of one blocks).
pub(crate) fn tail(path: &Path, max: u64) -> Option<Tail> {
    let size = std::fs::metadata(path).ok().filter(std::fs::Metadata::is_file)?.len();
    let from = size.saturating_sub(max);
    let mut file = std::fs::File::open(path).ok()?;
    let mut bytes = Vec::new();

    file.seek(SeekFrom::Start(from)).ok()?;
    file.take(max).read_to_end(&mut bytes).ok()?;
    let text = String::from_utf8_lossy(&bytes);

    let text = if from > 0 {
        text.split_once('\n').map_or("", |(_, rest)| rest)
    } else {
        &text
    };

    Some(Tail {
        text: text.to_string(),
        size,
    })
}

/// The output file a background command's RESULT names (`Output is being written to: <path>`).
pub(crate) fn named_output(result: &str) -> Option<String> {
    let (_, rest) = result.split_once("Output is being written to: ")?;
    let path = rest.split_whitespace().next()?.trim_end_matches('.');

    (!path.is_empty()).then(|| path.to_string())
}

/// Claude Code's output file of task ID of SESSION below ROOTS (temp dirs):
/// `ROOT/claude-<uid>/<project>/<SESSION>/tasks/<ID>.output`. A Monitor's result names 0 path.
pub(crate) fn task_output(roots: &[PathBuf], session: &str, id: &str) -> Option<PathBuf> {
    // both come from the event log (an agent wrote them): never a path of their own
    if !plain_name(session) || !plain_name(id) {
        return None;
    }

    roots
        .iter()
        .flat_map(|root| dirs(root))
        .filter(|dir| {
            dir.file_name()
                .is_some_and(|name| name.to_string_lossy().starts_with("claude-"))
        })
        .flat_map(|claude| dirs(&claude))
        .map(|project| project.join(session).join("tasks").join(format!("{id}.output")))
        .find(|path| path.is_file())
}

fn plain_name(name: &str) -> bool {
    !name.is_empty()
        && name
            .chars()
            .all(|letter| letter.is_ascii_alphanumeric() || letter == '-' || letter == '_')
}

fn dirs(path: &Path) -> Vec<PathBuf> {
    std::fs::read_dir(path)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .filter(|entry| entry.is_dir())
        .collect()
}

/// The temp dirs the agents of THREAD write: the owner's, `/tmp`, and each sandboxed agent's
/// own (`codehead-<THREAD>-<agent>` in the owner's).
pub(crate) fn temp_roots(thread: &str) -> Vec<PathBuf> {
    // temp dir: read only, the dirs the harnesses of the agents write their task output to
    let temp = std::env::temp_dir();
    let own = format!("codehead-{thread}-");

    // temp dir: read only, Claude Code's fixed one when TMPDIR is elsewhere
    let mut roots = vec![temp.clone(), PathBuf::from("/tmp")];

    roots.dedup();

    roots.extend(dirs(&temp).into_iter().filter(|dir| {
        dir.file_name()
            .is_some_and(|name| name.to_string_lossy().starts_with(&own))
    }));

    roots
}

/// The file COMMAND writes or watches: the file a `tail -f` follows (a Monitor), else the file
/// its stdout goes to (`job > "$S/ci.log" 2>&1`), below the dir a `cd` before it went to. None:
/// 0 such file, or a path only the shell knows (`$LOG` it does not set itself).
pub(crate) fn target_file(command: &str) -> Option<String> {
    let tokens = tokens(command);
    let (at, path) = followed_file(&tokens).or_else(|| written_file(&tokens))?;

    match dir_before(&tokens[..at]) {
        _ if absolute(&path) => Some(path),
        Dir::Here => Some(path),
        Dir::At(dir) => Some(format!("{}/{path}", dir.trim_end_matches('/'))),
        Dir::Unknown => None,
    }
}

/// Where the `cd`s before a command left the shell.
enum Dir {
    /// 0 `cd`: the command's own dir.
    Here,
    /// `cd web && cd app` → `web/app`.
    At(String),
    /// `cd -`, `cd` alone, `cd $X`: a dir only the shell knows.
    Unknown,
}

fn dir_before(tokens: &[Token]) -> Dir {
    let mut dir = Dir::Here;
    let mut start = true;

    for (i, token) in tokens.iter().enumerate() {
        let command_start = std::mem::replace(&mut start, *token == Token::Separator);

        if !command_start || *token != Token::Word("cd".into()) {
            continue;
        }

        let to = match tokens.get(i + 1) {
            Some(Token::Word(to)) if to != "-" => file_path(to),
            _ => None,
        };

        dir = match (to, dir) {
            (Some(to), _) if absolute(&to) => Dir::At(to),
            (Some(to), Dir::At(from)) => Dir::At(format!("{}/{to}", from.trim_end_matches('/'))),
            (Some(to), Dir::Here) => Dir::At(to),
            (None, _) | (Some(_), Dir::Unknown) => Dir::Unknown,
        };
    }

    dir
}

/// PATH starts at the root or the home: 0 dir before it counts.
fn absolute(path: &str) -> bool {
    path.starts_with('/') || path == "~" || path.starts_with("~/")
}

/// The file the 1st `tail` of TOKENS follows (`tail -f <file> | grep …`), with its index.
fn followed_file(tokens: &[Token]) -> Option<(usize, String)> {
    let tail = Token::Word("tail".into());
    let begin = tokens.iter().position(|token| *token == tail)?;
    let mut follows = false;
    let mut count = false;

    for (i, token) in tokens.iter().enumerate().skip(begin + 1) {
        let Token::Word(word) = token else {
            return None;
        };

        // the number of `-n 5`
        if std::mem::take(&mut count) {
            continue;
        }

        let Some(flag) = word.strip_prefix('-') else {
            return follows.then(|| file_path(word).map(|path| (i, path))).flatten();
        };

        let long = flag.starts_with('-');

        follows |= flag.starts_with("-follow") || (!long && flag.contains(['f', 'F']));
        count = !long && flag.ends_with(['n', 'c', 's']);
    }

    None
}

/// The 1st file TOKENS send stdout to (`>`, `>>`, `1>`, `&>`), with its index: never a
/// descriptor (`>&2`).
fn written_file(tokens: &[Token]) -> Option<(usize, String)> {
    tokens.windows(2).enumerate().find_map(|(i, pair)| match pair {
        [Token::Redirect(operator), Token::Word(word)]
            if matches!(
                operator.as_str(),
                ">" | ">>" | ">|" | "1>" | "1>>" | "1>|" | "&>" | "&>>"
            ) =>
        {
            file_path(word).map(|path| (i, path))
        }
        _ => None,
    })
}

/// PATH as a file to read: 0 shell text left in it (`$X`, `` ` ``), 0 device (`/dev/null`).
fn file_path(path: &str) -> Option<String> {
    let device = path.starts_with("/dev/");

    (!path.is_empty() && !device && !path.contains(['$', '`'])).then(|| path.to_string())
}

/// PATH of a command run in DIR: absolute as it is, `~/…` in the home, else below DIR.
pub(crate) fn resolve(dir: &Path, path: &str) -> String {
    let resolved = match path.strip_prefix("~/") {
        Some(rest) => crate::infra::config::home().join(rest),
        None => dir.join(path),
    };

    resolved.display().to_string()
}

#[cfg(test)]
#[path = "monitor_output_tests.rs"]
mod tests;
