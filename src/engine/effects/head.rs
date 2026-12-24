//! What a git command did to a checkout: its commit, or the commits and files it brought.

use std::path::Path;

use crate::domain::outcome::command;
use crate::engine::store::effect::Head;
use crate::infra::git::line;

/// COMMAND in DIR moved HEAD from BEFORE to AFTER and changed PATHS. None: nothing to tell.
pub(super) fn read(dir: &Path, command: &str, before: &str, after: &str, paths: &[String]) -> Option<Head> {
    let takes = command::takes(command);
    let commit = command::commits(command) || !takes;

    if before == after {
        return (takes && !paths.is_empty()).then(|| Head {
            files: paths.len(),
            ..Head::default()
        });
    }

    let count = |range: &str| line(dir, &["rev-list", "--count", range])?.parse::<usize>().ok();

    // BEFORE is empty on a repo's 1st commit
    let first = before.is_empty();

    let range = if first {
        after.to_string()
    } else {
        format!("{before}..{after}")
    };

    let commits = count(&range).unwrap_or(1);
    let grown = line(dir, &["merge-base", before, after]).is_some_and(|base| base == before);

    // an amended commit: what it holds now, not only what the amend added
    let base = if first {
        crate::domain::changes::EMPTY_TREE.to_string()
    } else if grown {
        before.to_string()
    } else {
        format!("{after}^")
    };

    let stat = line(dir, &["diff", "--shortstat", &base, after]).unwrap_or_default();

    Some(Head {
        commit,
        commits,
        hash: line(dir, &["rev-parse", "--short", after]).unwrap_or_default(),
        subject: line(dir, &["log", "-1", "--format=%s", after]).unwrap_or_default(),
        branch: line(dir, &["branch", "--show-current"]).unwrap_or_default(),
        files: number_before(&stat, " file"),
        add: number_before(&stat, " insertion"),
        del: number_before(&stat, " deletion"),
    })
}

/// 4 of `4 files changed, 12 insertions(+)` for ` file`.
fn number_before(stat: &str, unit: &str) -> usize {
    stat.split(", ")
        .find_map(|part| part.split_once(unit))
        .and_then(|(number, _)| number.trim().parse().ok())
        .unwrap_or(0)
}
