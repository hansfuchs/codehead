//! The clones of lefthook's remote configs (`remotes:` of `lefthook.yml`):
//! `<common>/info/lefthook-remotes/<name>`. The owner's lefthook runs their scripts outside the
//! sandbox: the sandbox only reads them (`engine::sandbox`), the host clones and updates them
//! for a sandboxed `lefthook install` (`infra::shim_forward`), with the owner's keys (a private
//! repo of the org). 0 other repo: a GitHub repo of a thread checkout's owner only.

use std::path::{Path, PathBuf};

/// The dir in a shared git dir.
pub(crate) const DIR: &str = "info/lefthook-remotes";

/// The URL prefixes of a clone: GitHub over HTTPS or SSH.
const GITHUB: [&str; 3] = ["https://github.com/", "git@github.com:", "ssh://git@github.com/"];

/// The lefthook remotes dir CWD lies in (itself, or a clone right in it) of the shared git dir
/// of one of CHECKOUTS.
pub(crate) fn root_of(cwd: &Path, checkouts: &[PathBuf]) -> Option<PathBuf> {
    checkouts
        .iter()
        .filter_map(|checkout| {
            crate::infra::git::line(checkout, &["rev-parse", "--path-format=absolute", "--git-common-dir"])
        })
        .filter_map(|common| Path::new(&common).join(DIR).canonicalize().ok())
        .find(|root| cwd == root || cwd.parent() == Some(root.as_path()))
}

/// ARGS of git in CWD (ROOT: its lefthook remotes dir): Err(why) unless they clone a GitHub
/// repo of OWNERS into ROOT (`clone`), or fetch from a clone's REMOTES, or check out in it.
pub(crate) fn check(
    args: &[String],
    cwd: &Path,
    root: &Path,
    owners: &[String],
    remotes: &dyn Fn(&Path) -> Vec<String>,
) -> Result<(), String> {
    let in_clone = cwd.parent() == Some(root);

    match args.split_first() {
        Some((sub, rest)) if sub == "clone" && cwd == root => check_clone(rest, owners),
        Some((sub, rest)) if sub == "checkout" && in_clone => check_checkout(rest),
        Some((sub, _)) if sub == "fetch" && in_clone => {
            super::remote_calls::check_git(args, &remotes(cwd), &|_| "origin".to_string())
        }
        _ => Err(format!(
            "git {}: in {} only clone, fetch, checkout",
            args.join(" "),
            root.display()
        )),
    }
}

/// `git clone` ARGS (after `clone`): lefthook's options, a GitHub repo of OWNERS, a dir name.
fn check_clone(args: &[String], owners: &[String]) -> Result<(), String> {
    let mut operands = Vec::new();
    let mut words = args.iter();

    while let Some(word) = words.next() {
        let (name, inline) = match word.split_once('=') {
            Some((name, value)) if name.starts_with("--") => (name, Some(value.to_string())),
            _ => (word.as_str(), None),
        };

        match name {
            "--quiet" | "-q" | "--single-branch" | "--no-tags" => {}
            "--depth" | "--branch" | "-b" | "--origin" | "-o" => {
                let value = inline.or_else(|| words.next().cloned()).unwrap_or_default();

                check_option(name, &value)?;
            }
            _ if word.starts_with('-') => return Err(format!("git clone {word}: not run by the host")),
            _ => operands.push(word.as_str()),
        }
    }

    let [url, dir] = operands.as_slice() else {
        return Err("git clone: a URL and a dir name".into());
    };

    let repo = GITHUB
        .iter()
        .find_map(|prefix| url.strip_prefix(prefix))
        .and_then(|_| super::remote_rules::github_repo(url))
        .ok_or_else(|| format!("git clone {url}: only a GitHub repo"))?;
    let owner = repo.split('/').next().unwrap_or_default();

    if !owners.iter().any(|known| known.eq_ignore_ascii_case(owner)) {
        return Err(format!("git clone {url}: only a repo of {}", owners.join(", ")));
    }

    check_name(dir)
}

/// Clone option NAME with VALUE.
fn check_option(name: &str, value: &str) -> Result<(), String> {
    let valid = match name {
        "--depth" => !value.is_empty() && value.bytes().all(|byte| byte.is_ascii_digit()),
        "--origin" | "-o" => value == "origin",
        _ => is_ref(value),
    };

    if valid {
        return Ok(());
    }

    Err(format!("git clone {name} {value}: not run by the host"))
}

/// `git checkout` ARGS (after `checkout`): `-q`, `-f`, 1 ref.
fn check_checkout(args: &[String]) -> Result<(), String> {
    let refs: Vec<&String> = args
        .iter()
        .filter(|arg| !matches!(arg.as_str(), "-q" | "--quiet" | "-f" | "--force"))
        .collect();

    match refs.as_slice() {
        [name] if is_ref(name) => Ok(()),
        _ => Err(format!("git checkout {}: only 1 ref", args.join(" "))),
    }
}

/// NAME is a branch, tag or `FETCH_HEAD`: 0 option, 0 `..`.
fn is_ref(name: &str) -> bool {
    !name.is_empty()
        && !name.starts_with('-')
        && !name.contains("..")
        && name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"._/-".contains(&byte))
}

/// DIR: 1 path part, 0 hidden dir.
fn check_name(dir: &str) -> Result<(), String> {
    let valid = !dir.is_empty()
        && !dir.starts_with('.')
        && dir
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"._-".contains(&byte));

    if valid {
        return Ok(());
    }

    Err(format!("git clone … {dir}: 1 dir name"))
}

#[cfg(test)]
#[path = "lefthook_remotes_tests.rs"]
mod tests;
