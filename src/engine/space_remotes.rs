//! Wall 3 of the spaces plan, host side: the git and gh calls the host runs for a thread of a
//! space (`remote_calls`) reach only the space's GitHub owners (`github.owners`), with the
//! space's gh login, ssh key and git identity. The owner check reads the URL git really uses
//! (`pushurl`, `insteadOf`, `pushInsteadOf`, an ssh host alias). A refusal names the rule, never
//! a path. A thread of 0 space: 0 wall.

use std::path::Path;

use crate::domain::spaces::{Space, lists_owner, remote_owner};

/// git config or env pairs: (key, value).
pub(crate) type Pairs = Vec<(String, String)>;

/// The ssh host of github.com over port 443 (`Hostname ssh.github.com` in `~/.ssh/config`).
const GITHUB_SSH: &str = "ssh.github.com";

/// git's call ARGS (subcommand first) at DIR of a thread of SPACE: each URL it reaches is at an
/// owner of SPACE. The remote: the one named, else DEFAULT's; `--all` of fetch / pull: each of
/// REMOTES. 0 space: Ok.
pub(crate) fn check_git(
    args: &[String],
    dir: &Path,
    space: Option<&Space>,
    remotes: &[String],
    default: &dyn Fn(&str) -> String,
) -> Result<(), String> {
    let (Some(space), Some((sub, rest))) = (space, args.split_first()) else {
        return Ok(());
    };

    let named = super::remote_rules::git_operand(sub, rest)?.unwrap_or_else(|| default(sub));
    let every = matches!(sub.as_str(), "fetch" | "pull") && rest.iter().any(|arg| arg == "--all");
    let checked = if every { remotes.to_vec() } else { vec![named] };

    for name in &checked {
        let reached = urls(dir, name, sub == "push");

        check_urls(
            space,
            sub,
            &format!("remote {name}"),
            &reached,
            &crate::infra::ssh::hostname,
        )?;
    }

    Ok(())
}

/// `git clone` ARGS (subcommand first) at DIR of a thread of SPACE: its URL, `insteadOf` applied
/// (`ls-remote --get-url`), at an owner of SPACE. 0 space, another subcommand: Ok.
pub(crate) fn check_clone(args: &[String], dir: &Path, space: Option<&Space>) -> Result<(), String> {
    let (Some(space), Some((sub, rest))) = (space, args.split_first()) else {
        return Ok(());
    };
    if sub != "clone" {
        return Ok(());
    }

    let reached: Vec<String> = rest
        .iter()
        .filter(|arg| !arg.starts_with('-') && remote_owner(arg).is_some())
        .filter_map(|url| crate::infra::git::line(dir, &["ls-remote", "--get-url", url]))
        .collect();

    check_urls(space, sub, "its URL", &reached, &crate::infra::ssh::hostname)
}

/// The URLs git's call to REMOTE at DIR reaches, `insteadOf` applied: its push URLs (PUSH:
/// `pushurl`, `pushInsteadOf`), else its fetch URLs.
pub(crate) fn urls(dir: &Path, remote: &str, push: bool) -> Vec<String> {
    let mut args = vec!["remote", "get-url", "--all"];

    if push {
        args.push("--push");
    }

    args.push(remote);

    crate::infra::git::stdout(dir, &args).map_or_default(|out| {
        out.lines()
            .map(str::trim)
            .filter(|line| !line.is_empty())
            .map(String::from)
            .collect()
    })
}

/// Each of URLS (of git's SUB, WHAT names them: `remote origin`) at an owner of SPACE.
/// HOSTNAME: the host ssh reaches for an alias (`ssh -G`). 0 URL, 0 owner, an alias ssh does not
/// know: refused.
pub(crate) fn check_urls(
    space: &Space,
    sub: &str,
    what: &str,
    urls: &[String],
    hostname: &dyn Fn(&str) -> Option<String>,
) -> Result<(), String> {
    let none = || format!("{sub} refused: {what} names 0 GitHub owner of space {}", space.name);

    if urls.is_empty() {
        return Err(none());
    }

    for url in urls {
        let (host, owner) = resolve(url, hostname).ok_or_else(none)?;
        if !lists_owner(space, &host, &owner) {
            return Err(refusal(sub, &owner, space));
        }
    }

    Ok(())
}

/// `SUB refused: OWNER is not a GitHub owner of space NAME`.
pub(crate) fn refusal(sub: &str, owner: &str, space: &Space) -> String {
    format!("{sub} refused: {owner} is not a GitHub owner of space {}", space.name)
}

/// Host and owner of URL, lower case; an ssh URL's host as ssh reaches it (HOSTNAME: `ssh -G`
/// of an alias, `github-work` → `github.com`). None: 0 owner, or ssh knows 0 such host.
pub(crate) fn resolve(url: &str, hostname: &dyn Fn(&str) -> Option<String>) -> Option<(String, String)> {
    let (host, owner) = remote_owner(url)?;
    let scheme = url.trim().split_once("://").map(|(scheme, _)| scheme);

    if !matches!(scheme, None | Some("ssh" | "git+ssh" | "ssh+git")) {
        return Some((host, owner));
    }

    let real = hostname(&host)?.to_lowercase();

    let real = if real == GITHUB_SSH {
        "github.com".to_string()
    } else {
        real
    };

    Some((real, owner))
}

/// The `-R` / `--repo` flags of gh's COMMAND in WORDS of a thread of SPACE: each names a repo of
/// SPACE's owners (`OWNER/NAME`, `HOST/OWNER/NAME`). Ok: the indexes of the flags and their
/// values (the refused-flag check skips them).
pub(crate) fn gh_repo_flags(command: &str, words: &[&String], space: &Space) -> Result<Vec<usize>, String> {
    let mut flags = Vec::new();

    for (i, word) in words.iter().enumerate() {
        let value = match word.as_str() {
            "-R" | "--repo" => words.get(i + 1).map(|value| value.as_str()),
            _ => word.strip_prefix("--repo="),
        };
        let Some(value) = value else {
            continue;
        };

        let (host, owner) = gh_repo_owner(value).ok_or_else(|| format!("gh {command} -R {value}: OWNER/NAME only"))?;
        if !lists_owner(space, &host, &owner) {
            return Err(refusal(&format!("gh {command} -R"), &owner, space));
        }

        flags.push(i);

        if !word.starts_with("--repo=") {
            flags.push(i + 1);
        }
    }

    Ok(flags)
}

/// Host and owner of gh's `-R` VALUE: `OWNER/NAME` (github.com) or `HOST/OWNER/NAME`.
fn gh_repo_owner(value: &str) -> Option<(String, String)> {
    let parts: Vec<String> = value.to_lowercase().split('/').map(String::from).collect();
    if parts.iter().any(|part| part.is_empty() || part == "..") {
        return None;
    }

    match parts.as_slice() {
        [owner, _] => Some(("github.com".to_string(), owner.clone())),
        [host, owner, _] => Some((host.clone(), owner.clone())),
        _ => None,
    }
}

/// gh api's PATH (`repos/OWNER/…`, `orgs/OWNER/…`) or a repo (`OWNER/NAME`) of SPACE's owners at
/// github.com.
pub(crate) fn owns_path(space: &Space, path: &str) -> bool {
    let parts: Vec<&str> = path.split(['/', '?']).collect();
    let (["repos" | "orgs", owner, ..] | [owner, _]) = parts.as_slice() else {
        return false;
    };

    !path.contains("..") && lists_owner(space, "github.com", &owner.to_lowercase())
}

/// The env of a host-run call of a thread of SPACE (`remote_calls`), host only: TOKEN (the
/// space's gh login) as `GH_TOKEN`, and git's config (`GIT_CONFIG_COUNT`): the space's ssh key
/// alone, its git identity, GitHub over HTTPS through gh (GH: its path) with TOKEN only. A space
/// user without TOKEN: 0 HTTPS login at all, never the owner's default.
pub(crate) fn host_env(space: &Space, token: Option<&str>, gh: &Path) -> (Pairs, Pairs) {
    let env: Vec<(String, String)> = token
        .map(|token| ("GH_TOKEN".to_string(), token.to_string()))
        .into_iter()
        .collect();
    let mut git = sandbox_config(space);

    if !space.github.ssh_key.is_empty() {
        let key = crate::infra::config::expand(&space.github.ssh_key);
        let command = format!(
            "ssh -i {} -o IdentitiesOnly=yes",
            crate::infra::ssh::quote(&key.display().to_string())
        );

        git.push(("core.sshCommand".to_string(), command));
    }

    if !space.github.user.is_empty() {
        let helper = "credential.https://github.com.helper".to_string();

        // an empty helper drops the owner's own ones (a keychain of another login)
        git.push((helper.clone(), String::new()));

        git.extend(token.map(|_| {
            let gh = crate::infra::ssh::quote(&gh.display().to_string());

            (helper, format!("!{gh} auth git-credential"))
        }));
    }

    (env, git)
}

/// git's config of a sandbox of a thread of SPACE: its git identity only (a commit there).
pub(crate) fn sandbox_config(space: &Space) -> Vec<(String, String)> {
    (!space.git.email.is_empty())
        .then(|| ("user.email".to_string(), space.git.email.clone()))
        .into_iter()
        .collect()
}

/// `sandbox_config` of THREAD's space. 0 thread, 0 space, its file gone: none.
pub(crate) fn thread_config(thread: Option<&crate::engine::store::Thread>) -> Vec<(String, String)> {
    crate::domain::spaces::find(thread.and_then(|thread| thread.space.as_deref()))
        .ok()
        .flatten()
        .map(|space| sandbox_config(&space))
        .unwrap_or_default()
}

#[cfg(test)]
#[path = "space_remotes_tests.rs"]
mod tests;
