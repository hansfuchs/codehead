//! The branches, tags and replace refs of a thread's repo: the owner hears when an agent's turn
//! moved one that is not its own. The sandbox lets an agent write its shared git dir (its
//! commits land there), so it can move any branch: `main` at its own commit, and a thread
//! started from `main` would start from the agent's code. The host notes the refs (and the
//! branches the thread's checkouts are on: its own) when a turn starts; at its end each other
//! ref that moved is named with the command that puts it back. 0 automatic put-back: the owner
//! may have moved it (a commit in the main checkout while the agent worked). Scripts codehead
//! runs as the owner never come from a branch (`store::Thread::base_commit`).

use std::collections::BTreeMap;
use std::path::Path;

/// Branches and tags of a repo: ref name → object.
pub(crate) type Refs = BTreeMap<String, String>;

/// The branches and tags of the repo of DIR. None: 0 repo there.
pub(crate) fn snapshot(dir: &Path) -> Option<Refs> {
    let out = crate::infra::git::stdout(
        dir,
        &[
            "for-each-ref",
            "--format=%(refname) %(objectname)",
            "refs/heads",
            "refs/tags",
            "refs/replace",
        ],
    )?;

    Some(
        out.lines()
            .filter_map(|line| line.split_once(' '))
            .map(|(name, object)| (name.to_string(), object.to_string()))
            .collect(),
    )
}

/// The thread's own branches (it commits there): each checkout's branch in the thread record,
/// else the one it is on now. Never HEAD when the record names one: the agent writes HEAD
/// (`git symbolic-ref HEAD refs/heads/main` would make `main` its own).
pub(crate) fn own_branches(checkouts: &[crate::engine::store::Checkout]) -> Vec<String> {
    checkouts
        .iter()
        .filter_map(|checkout| match &checkout.branch {
            Some(branch) => Some(format!("refs/heads/{branch}")),
            None => crate::infra::git::line(Path::new(&checkout.dir), &["symbolic-ref", "-q", "HEAD"]),
        })
        .collect()
}

/// The refs of DIR's repo that moved, went or (replace refs) came since BEFORE, but OWN: each
/// with the command that puts it back.
pub(crate) fn report(dir: &Path, before: &Refs, own: &[String]) -> Vec<String> {
    let Some(now) = snapshot(dir) else {
        return Vec::new();
    };

    let mut lines: Vec<String> = moved(before, &now, own)
        .into_iter()
        .map(|(name, object)| format!("{name}: `git update-ref {name} {object}`"))
        .collect();

    lines.extend(
        now.keys()
            .filter(|name| name.starts_with("refs/replace/") && !before.contains_key(*name))
            .map(|name| format!("{name} (new): `git update-ref -d {name}`")),
    );
    lines
}

/// The refs of BEFORE that NOW has elsewhere or 0 more, but OWN: (ref, its object in BEFORE).
pub(crate) fn moved(before: &Refs, now: &Refs, own: &[String]) -> Vec<(String, String)> {
    before
        .iter()
        .filter(|(name, object)| !own.contains(name) && now.get(*name) != Some(object))
        .map(|(name, object)| (name.clone(), object.clone()))
        .collect()
}

#[cfg(test)]
#[path = "ref_guard_tests.rs"]
mod tests;
