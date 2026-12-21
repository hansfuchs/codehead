//! Paths that are never the work of a checkout: temp and scratch files, nested repos, a sandbox's empty mount points.

use std::path::Path;

/// PATH names a temp or scratch file: Claude Code's atomic write, vim's swap and backup, emacs's lock and auto save.
pub(crate) fn transient(path: &str) -> bool {
    let name = path.trim_end_matches('/').rsplit('/').next().unwrap_or_default();

    name == "4913"
        || name.ends_with('~')
        || name.starts_with(".#")
        || (name.len() > 2 && name.starts_with('#') && name.ends_with('#'))
        || vim_swap(name)
        || atomic_temp(name)
}

/// REL is a nested repo or worktree: git lists it as `<dir>/`, or the dir holds a `.git` entry.
pub(crate) fn nested_repository(top: &Path, rel: &str) -> bool {
    rel.ends_with('/') || top.join(rel).join(".git").exists()
}

/// The paths Claude Code's sandbox masks in the work dir: an absent one gets an empty file that outlives the session.
const SANDBOX_MOUNTS: [&str; 24] = [
    ".bash_profile",
    ".bashrc",
    ".gitconfig",
    ".gitmodules",
    ".idea",
    ".mcp.json",
    ".profile",
    ".ripgreprc",
    ".vscode",
    ".zprofile",
    ".zshrc",
    ".claude/agents",
    ".claude/commands",
    ".claude/hooks",
    ".claude/launch.json",
    ".claude/loop.md",
    ".claude/output-styles",
    ".claude/routines",
    ".claude/rules",
    ".claude/scheduled_tasks.json",
    ".claude/settings.json",
    ".claude/settings.local.json",
    ".claude/skills",
    ".claude/workflows",
];

/// REL (untracked, in DIR) is a sandbox's mount point: a masked path, 0 bytes. With text in it: the owner's file.
pub(crate) fn sandbox_mount(dir: &Path, rel: &str) -> bool {
    SANDBOX_MOUNTS.contains(&rel)
        && std::fs::symlink_metadata(dir.join(rel)).is_ok_and(|entry| entry.is_file() && entry.len() == 0)
}

/// The untracked sandbox mount points of DIR as pathspecs that keep them out of `git add -A`.
pub(crate) fn sandbox_mount_excludes(dir: &Path) -> Vec<String> {
    let args = [
        &["ls-files", "--others", "--exclude-standard", "-z", "--"][..],
        &SANDBOX_MOUNTS,
    ]
    .concat();

    crate::infra::git::stdout(dir, &args)
        .unwrap_or_default()
        .split('\0')
        .filter(|rel| sandbox_mount(dir, rel))
        .map(|rel| format!(":(exclude){rel}"))
        .collect()
}

fn vim_swap(name: &str) -> bool {
    let Some(stem) = name.strip_prefix('.') else {
        return false;
    };
    let Some((_, extension)) = stem.rsplit_once('.') else {
        return false;
    };

    let bytes = extension.as_bytes();

    // `.swx`: vim's probe of the swap dir, `.swp` … `.swa`: 1 per open copy of the file
    bytes.len() == 3 && bytes[0] == b's' && bytes[1] == b'w' && (bytes[2] == b'x' || (b'a'..=b'p').contains(&bytes[2]))
}

fn atomic_temp(name: &str) -> bool {
    let Some((_, tail)) = name.rsplit_once(".tmp.") else {
        return false;
    };

    let hex = |text: &str, count: usize| text.len() == count && text.bytes().all(|byte| byte.is_ascii_hexdigit());

    match tail.split_once('.') {
        Some((pid, suffix)) => !pid.is_empty() && pid.bytes().all(|byte| byte.is_ascii_digit()) && hex(suffix, 12),
        None => hex(tail, 8),
    }
}

#[cfg(test)]
#[path = "stray_paths_tests.rs"]
mod tests;
