//! git calls of a sandboxed agent that write what the sandbox keeps read only: `.git/config`
//! (upstreams, sparse checkout, submodules), `packed-refs` (a delete, a rename, a gc), a peer
//! worktree's git dir (remove, move, prune). The git shim sends them to the host
//! (`engine::repo_writes`), which checks and runs them. The rest of each subcommand (a listing,
//! a new branch) runs in the sandbox.

use std::ffi::OsString;

/// git subcommands with calls the host runs.
pub(crate) const WRITES: [&str; 9] = [
    "branch",
    "tag",
    "update-ref",
    "gc",
    "pack-refs",
    "maintenance",
    "worktree",
    "sparse-checkout",
    "submodule",
];

/// `git branch` options that delete, move or copy a branch or set its upstream (`--track=X`:
/// the same option).
const BRANCH_LONG: [&str; 7] = [
    "--delete",
    "--move",
    "--copy",
    "--set-upstream-to",
    "--unset-upstream",
    "--track",
    "--edit-description",
];

/// The 1-letter forms of `BRANCH_LONG`, alone or in a cluster (`-df`).
const BRANCH_SHORT: [char; 8] = ['d', 'D', 'm', 'M', 'c', 'C', 'u', 't'];

/// COMMAND (subcommand first) runs in the host.
pub(crate) fn host_write(command: &[OsString]) -> bool {
    let Some((sub, rest)) = command.split_first() else {
        return false;
    };

    let words: Vec<String> = rest.iter().map(|arg| arg.to_string_lossy().into_owned()).collect();
    let action = words.iter().find(|word| !word.starts_with('-')).map(String::as_str);

    match sub.to_string_lossy().as_ref() {
        "branch" => words
            .iter()
            .any(|word| long(word, &BRANCH_LONG) || short(word, &BRANCH_SHORT)),
        "tag" => words.iter().any(|word| word == "--delete" || short(word, &['d'])),
        "update-ref" => words.iter().any(|word| word == "-d"),
        "gc" | "pack-refs" | "maintenance" => true,
        "worktree" => matches!(action, Some("remove" | "move" | "prune" | "repair")),
        "sparse-checkout" => action.is_some_and(|action| action != "list"),
        "submodule" => action.is_some_and(|action| !matches!(action, "status" | "summary" | "foreach")),
        _ => false,
    }
}

/// WORD is 1 of NAMES, alone or with its value (`--track=direct`).
fn long(word: &str, names: &[&str]) -> bool {
    names
        .iter()
        .any(|name| word == *name || word.strip_prefix(name).is_some_and(|rest| rest.starts_with('=')))
}

/// WORD is a cluster of 1-letter options with 1 of LETTERS.
pub(crate) fn short(word: &str, letters: &[char]) -> bool {
    word.strip_prefix('-')
        .filter(|rest| !rest.starts_with('-'))
        .is_some_and(|rest| rest.chars().any(|letter| letters.contains(&letter)))
}

#[cfg(test)]
#[path = "shim_writes_tests.rs"]
mod tests;
