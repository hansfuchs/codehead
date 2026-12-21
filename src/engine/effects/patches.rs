//! The net patch of a row: 2 trees of a checkout compared, only the paths the row touched.

use std::collections::BTreeSet;
use std::ffi::OsStr;
use std::path::Path;
use std::time::Duration;

use crate::domain::changes::{FileDiff, Kind, Status, parse};
use crate::engine::edits;
use crate::engine::store::effect::{Touched, What};

/// Over this a row's patch drops its largest files: they keep their names and counts.
const PATCH_MAX: usize = 256 * 1024;
/// Paths per git call: far under the kernel's limit for arguments.
const PATHS: usize = 500;
const WAIT: Duration = Duration::from_secs(20);

/// `git ARGS` in DIR with the objects thread ID keeps.
pub(super) fn git(id: &str, dir: &Path, args: &[&str]) -> Option<Vec<u8>> {
    let (_, objects) = edits::git_paths(dir)?;
    let store = super::objects(id);
    let env: [(&str, &OsStr); 3] = [
        ("GIT_OBJECT_DIRECTORY", store.as_os_str()),
        ("GIT_ALTERNATE_OBJECT_DIRECTORIES", objects.as_os_str()),
        ("GIT_LITERAL_PATHSPECS", OsStr::new("1")),
    ];
    let finished = crate::infra::git::finished(dir, args, &env, None, WAIT).ok()?;

    finished.success().then_some(finished.stdout)
}

/// The paths that differ between the trees FROM and TO.
pub(super) fn changed(id: &str, dir: &Path, from: &str, to: &str) -> Vec<String> {
    if from == to {
        return Vec::new();
    }

    let names = git(
        id,
        dir,
        &["diff-tree", "-r", "-z", "--name-only", "--no-renames", from, to],
    )
    .unwrap_or_default();

    String::from_utf8_lossy(&names)
        .split('\0')
        .filter(|path| !path.is_empty())
        .map(String::from)
        .collect()
}

/// A page to read: its patch holds the whole text, so that the chat can show both versions.
pub(crate) fn is_prose(path: &str) -> bool {
    let extension = path.rsplit_once('.').map_or("", |(_, extension)| extension);

    matches!(extension, "md" | "mdx" | "markdown")
}

/// The patch between the 2 TREES of DIR, only PATHS. ROOT stands before their names.
pub(super) fn net(id: &str, (dir, root): (&Path, &str), trees: [&str; 2], paths: &BTreeSet<String>) -> String {
    let (prose, code): (Vec<&str>, Vec<&str>) = paths.iter().map(String::as_str).partition(|path| is_prose(path));
    let mut patch = diff(id, (dir, root), trees, "-U3", &code);

    patch.push_str(&diff(id, (dir, root), trees, "-U100000", &prose));

    patch
}

fn diff(id: &str, (dir, root): (&Path, &str), trees: [&str; 2], context: &str, paths: &[&str]) -> String {
    let prefixes = [format!("--src-prefix=a/{root}"), format!("--dst-prefix=b/{root}")];
    let mut patch = String::new();

    for some in paths.chunks(PATHS) {
        let mut args = vec!["-c", "core.quotepath=off", "diff-tree", "-r", "-p", "-M"];

        args.extend(["--full-index", "--no-ext-diff", "--no-textconv", "--no-color"]);
        args.extend(prefixes.iter().map(String::as_str));
        args.extend([context, trees[0], trees[1], "--"]);
        args.extend(some);

        let part = git(id, dir, &args).unwrap_or_default();

        patch.push_str(&String::from_utf8_lossy(&part));
    }

    patch
}

/// The files of PATCH, then those of PATHS that are as they were again. ROOT stands before their
/// names.
pub(super) fn touched(patch: &str, paths: &BTreeSet<String>, root: &str) -> Vec<Touched> {
    // block by block: a block that parses to 0 files takes its note along
    let files: Vec<(FileDiff, &str)> = blocks(patch)
        .into_iter()
        .flat_map(|block| parse(block).into_iter().map(move |file| (file, mode_note(block))))
        .collect();

    // git writes the names of a rename without the prefix
    let full = |path: &str| {
        if path.starts_with(root) {
            path.to_string()
        } else {
            format!("{root}{path}")
        }
    };

    let back: Vec<Touched> = paths
        .iter()
        .filter(|path| {
            !files
                .iter()
                .any(|(file, _)| full(&file.path) == full(path) || file.old_path.as_deref() == Some(path))
        })
        .map(|path| Touched {
            path: path.clone(),
            what: What::Back,
            ..Touched::default()
        })
        .collect();

    files
        .iter()
        .map(|(file, note)| one(file, note))
        .chain(back)
        .map(|file| Touched {
            path: full(&file.path),
            ..file
        })
        .collect()
}

fn one(file: &FileDiff, mode: &str) -> Touched {
    let (what, mut note) = match file.status {
        _ if file.binary && file.status == Status::Modified => (What::Binary, String::new()),
        Status::Modified => (What::Edited, String::new()),
        Status::New => (What::New, String::new()),
        Status::Deleted => (What::Deleted, String::new()),
        Status::Renamed => (
            What::Renamed,
            format!("was {}", file.old_path.as_deref().unwrap_or_default()),
        ),
    };

    if note.is_empty() {
        note = mode.to_string();
    }

    if note.is_empty() && only_line_ends(file) {
        note = "only line ends".into();
    }

    Touched {
        path: file.path.clone(),
        add: file.add,
        del: file.del,
        what,
        note,
    }
}

/// Every line came back the same: `parse` reads lines without their `\r`.
fn only_line_ends(file: &FileDiff) -> bool {
    let side = |kind: Kind| {
        file.hunks
            .iter()
            .flat_map(|hunk| &hunk.lines)
            .filter(move |line| line.kind == kind)
            .map(|line| line.text.trim_end_matches('\r'))
    };

    file.add > 0 && file.add == file.del && side(Kind::Add).eq(side(Kind::Del))
}

/// What the header of BLOCK says that no line of a diff shows.
fn mode_note(block: &str) -> &'static str {
    let header = || block.lines().take_while(|line| !line.starts_with("@@"));
    let has = |text: &str| header().any(|line| line == text);

    if has("new mode 100755") {
        "now executable"
    } else if has("old mode 100755") {
        "no longer executable"
    } else if header().any(|line| line.ends_with(" 120000") || line.ends_with("mode 120000")) {
        "a link"
    } else if header().any(|line| line.ends_with(" 160000")) {
        "a submodule"
    } else {
        ""
    }
}

/// PATCH by file.
pub(crate) fn blocks(patch: &str) -> Vec<&str> {
    const START: &str = "diff --git ";
    let mut starts: Vec<usize> = patch
        .match_indices(START)
        .map(|(at, _)| at)
        .filter(|at| *at == 0 || patch.as_bytes()[at - 1] == b'\n')
        .collect();

    starts.push(patch.len());

    starts.windows(2).map(|pair| &patch[pair[0]..pair[1]]).collect()
}

/// PATCH at most `PATCH_MAX` long: the largest files lose their lines, never their header.
pub(super) fn cap(patch: &str) -> String {
    let blocks = blocks(patch);
    let mut sizes: Vec<(usize, usize)> = blocks.iter().enumerate().map(|(i, block)| (block.len(), i)).collect();
    let mut dropped = BTreeSet::new();
    let mut total = patch.len();

    sizes.sort_unstable();

    while total > PATCH_MAX {
        let Some((size, i)) = sizes.pop() else { break };

        total -= size;
        dropped.insert(i);
    }

    blocks
        .iter()
        .enumerate()
        .map(|(i, block)| {
            if dropped.contains(&i) {
                block
                    .split_inclusive("\n@@")
                    .next()
                    .unwrap_or_default()
                    .trim_end_matches("@@")
            } else {
                block
            }
        })
        .collect()
}
