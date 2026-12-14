//! The arguments the host runs for a sandboxed agent (`remote_calls`): allowlists, never deny
//! lists. git takes any unique prefix of a long option (`--upload-pa=` is `--upload-pack=`) and
//! gh takes grouped short flags (`-iXPOST`): a list of what is refused misses both.

use crate::domain::spaces::Space;

/// Long options of each git subcommand that take 0 value.
const GIT_FLAGS: [(&str, &[&str]); 4] = [
    (
        "push",
        &[
            "--force",
            "--force-with-lease",
            "--force-if-includes",
            "--no-force-if-includes",
            "--set-upstream",
            "--tags",
            "--follow-tags",
            "--no-follow-tags",
            "--delete",
            "--dry-run",
            "--quiet",
            "--verbose",
            "--porcelain",
            "--atomic",
            "--no-atomic",
            "--no-verify",
            "--progress",
            "--no-progress",
            "--all",
            "--branches",
            "--prune",
        ],
    ),
    (
        "fetch",
        &[
            "--all",
            "--prune",
            "--prune-tags",
            "--tags",
            "--no-tags",
            "--quiet",
            "--verbose",
            "--unshallow",
            "--force",
            "--dry-run",
            "--progress",
            "--no-progress",
            "--no-recurse-submodules",
            "--set-upstream",
            "--atomic",
            "--refetch",
            "--write-fetch-head",
            "--no-write-fetch-head",
        ],
    ),
    (
        "pull",
        &[
            "--rebase",
            "--no-rebase",
            "--ff-only",
            "--ff",
            "--no-ff",
            "--squash",
            "--no-squash",
            "--no-edit",
            "--autostash",
            "--no-autostash",
            "--commit",
            "--no-commit",
            "--prune",
            "--tags",
            "--no-tags",
            "--quiet",
            "--verbose",
            "--unshallow",
            "--force",
            "--dry-run",
            "--progress",
            "--no-progress",
            "--all",
            "--no-recurse-submodules",
        ],
    ),
    (
        "ls-remote",
        &[
            "--heads",
            "--branches",
            "--tags",
            "--refs",
            "--quiet",
            "--exit-code",
            "--symref",
            "--get-url",
        ],
    ),
];

/// Long options of each git subcommand with a value (`--depth=1` or `--depth 1`). An optional
/// value (`--rebase=merges`, `--force-with-lease=x`) only with `=`: those are flags here.
const GIT_VALUES: [(&str, &[&str]); 4] = [
    ("push", &["--push-option"]),
    (
        "fetch",
        &[
            "--depth",
            "--deepen",
            "--shallow-since",
            "--shallow-exclude",
            "--jobs",
            "--filter",
        ],
    ),
    ("pull", &["--depth", "--deepen", "--shallow-since", "--jobs"]),
    ("ls-remote", &["--sort"]),
];

/// Short flags of each git subcommand (grouped or alone, 0 value).
const GIT_SHORT: [(&str, &str); 4] = [
    ("push", "fudnqv"),
    ("fetch", "pPtqvfa"),
    ("pull", "rqvf"),
    ("ls-remote", "htq"),
];

/// Short flags of git with a value (alone: `-o x`).
const GIT_SHORT_VALUES: [(&str, &str); 4] = [("push", "o"), ("fetch", "j"), ("pull", "j"), ("ls-remote", "")];

/// gh commands and the actions of each that run in the host: reads, and writes the owner
/// expects of an agent (a pull request, a comment). 0 that deletes, merges, writes host files
/// or runs CI with its secrets.
const GH_ACTIONS: [(&str, &[&str]); 8] = [
    (
        "pr",
        &[
            "view", "list", "status", "checks", "diff", "create", "comment", "edit", "ready",
        ],
    ),
    ("issue", &["view", "list", "status", "create", "comment"]),
    ("run", &["view", "list", "watch"]),
    ("workflow", &["view", "list"]),
    ("repo", &["view"]),
    ("release", &["view", "list"]),
    ("api", &[]),
    // the login check agents run before a PR: masked token, 0 flag (`--show-token` refused)
    ("auth", &["status"]),
];

/// gh flags that read a file of the host, send to another repo or host, open a browser, or
/// (gh api) write: refused in every command.
const GH_REFUSED: [&str; 15] = [
    "--body-file",
    "--show-token",
    "--repo",
    "--web",
    "--hostname",
    "--input",
    "--field",
    "--raw-field",
    "--method",
    "--header",
    "--template",
    "--recover",
    "--editor",
    "--attach",
    "--preview",
];

/// gh short flags refused: per command (gh api: `-f`, `-F`, `-X`, `-H` write or set a method).
fn gh_short_refused(command: &str) -> &'static str {
    if command == "auth" {
        "th"
    } else if matches!(command, "api" | "repo") {
        "fFXHRwt"
    } else {
        "FRwTe"
    }
}

fn table<'table>(rows: &'table [(&str, &'table [&'table str])], sub: &str) -> &'table [&'table str] {
    rows.iter().find(|(name, _)| *name == sub).map_or(&[], |(_, list)| list)
}

fn letters(rows: &[(&str, &'static str)], sub: &str) -> &'static str {
    rows.iter().find(|(name, _)| *name == sub).map_or("", |(_, list)| list)
}

/// ARGS after git's SUB: each option allowed for SUB, spelled in full. Ok: the repository
/// operand (the 1st word that is no option), if any.
pub(crate) fn git_operand(sub: &str, args: &[String]) -> Result<Option<String>, String> {
    let mut operand = None;
    let mut words = args.iter();

    while let Some(arg) = words.next() {
        if arg == "--" {
            operand = operand.or_else(|| words.next().cloned());
            break;
        }

        let value_follows = match (arg.strip_prefix("--"), arg.strip_prefix('-')) {
            (Some(long), _) => long_option(sub, long)?,
            (None, Some(short)) => short_option(sub, short)?,
            (None, None) => {
                operand = operand.or_else(|| Some(arg.clone()));
                false
            }
        };

        // `--depth 1`, `-o x`: the value is the next word
        if value_follows {
            words.next();
        }
    }

    Ok(operand)
}

/// LONG (git's `--LONG` of SUB, maybe `name=value`): Ok(true) when its value is the next word.
fn long_option(sub: &str, long: &str) -> Result<bool, String> {
    let name = format!("--{}", long.split('=').next().unwrap_or_default());
    let flag = table(&GIT_FLAGS, sub).contains(&name.as_str());
    let with_argument = table(&GIT_VALUES, sub).contains(&name.as_str());
    if !flag && !with_argument {
        return Err(format!(
            "git {sub} --{long}: not run by the host (options in full only)"
        ));
    }

    Ok(with_argument && !flag && !long.contains('='))
}

/// SHORT (a group of git's short flags of SUB): Ok(true) when it is 1 flag with a value.
fn short_option(sub: &str, short: &str) -> Result<bool, String> {
    let alone = letters(&GIT_SHORT_VALUES, sub);
    if short.len() == 1 && alone.contains(short) {
        return Ok(true);
    }

    let allowed = letters(&GIT_SHORT, sub);
    if short.is_empty() || !short.chars().all(|letter| allowed.contains(letter)) {
        return Err(format!("git {sub} -{short}: not run by the host"));
    }

    Ok(false)
}

/// ARGS of gh (the command first): an action of `GH_ACTIONS`, 0 refused flag. A thread of SPACE
/// reaches the repos of its owners too (`space_remotes`).
pub(crate) fn check_gh(args: &[String], repo: Option<&str>, space: Option<&Space>) -> Result<(), String> {
    let command = args.first().map_or_default(String::as_str);
    let Some((_, actions)) = GH_ACTIONS.iter().find(|(name, _)| *name == command) else {
        return Err(format!("gh {command}: not run by the host"));
    };

    if !actions.is_empty() {
        let action = args.get(1).map_or_default(String::as_str);
        if !actions.contains(&action) {
            return Err(format!(
                "gh {command} {action}: not run by the host (only {})",
                actions.join(", ")
            ));
        }
    }

    let words = gh_words(command, args);

    let repo_flags = match space {
        Some(space) => super::space_remotes::gh_repo_flags(command, &words, space)?,
        None => Vec::new(),
    };

    // after `--` too: an operand there is still gh's
    if let Some((_, arg)) = words
        .iter()
        .enumerate()
        .find(|(i, arg)| !repo_flags.contains(i) && gh_refused(command, arg))
    {
        return Err(format!("gh {command} {arg}: not run by the host"));
    }

    gh_own_repo(command, args, repo, space)
}

/// gh flags of `pr` and `issue` whose value is the agent's own text (a title, a body).
const GH_TEXT: [&str; 4] = ["--title", "--body", "-t", "-b"];

/// ARGS of gh's COMMAND less the texts of `GH_TEXT`: a body is never a flag or a URL of gh's (a
/// list item starts with `-`, a link holds `://`). After `--` 0 flag takes a value.
fn gh_words<'arg>(command: &str, args: &'arg [String]) -> Vec<&'arg String> {
    let mut texts = matches!(command, "pr" | "issue");
    let mut text = false;
    let mut words = Vec::new();

    for arg in args.iter().skip(1) {
        if std::mem::take(&mut text) {
            continue;
        }

        texts &= arg != "--";
        text = texts && GH_TEXT.contains(&arg.as_str());

        if !(texts && (arg.starts_with("--title=") || arg.starts_with("--body="))) {
            words.push(arg);
        }
    }

    words
}

/// `gh api PATH` and `gh repo view NAME` reach this checkout's GitHub REPO (`owner/name`) only:
/// the owner's token reads every repo it may, the agent's call never leaves its own.
/// PATH is a user's public keys: `users/LOGIN/keys`, `users/LOGIN/ssh_signing_keys`.
fn public_keys(path: &str) -> bool {
    let parts: Vec<&str> = path.split('/').collect();

    matches!(parts.as_slice(), ["users", login, "keys" | "ssh_signing_keys"] if !login.is_empty() && *login != "..")
}

fn gh_own_repo(command: &str, args: &[String], repo: Option<&str>, space: Option<&Space>) -> Result<(), String> {
    if !matches!(command, "api" | "repo") {
        return Ok(());
    }

    let own = |path: &str| {
        let path = path.trim_start_matches('/');

        // `gh api /user`: the token owner's login, 0 repo; a user's public keys (a signer's check)
        (command == "api" && (path == "user" || public_keys(path)))
            || !path.contains("..")
                && repo.is_some_and(|repo| {
                    path == repo || path == format!("repos/{repo}") || path.starts_with(&format!("repos/{repo}/"))
                })
            || space.is_some_and(|space| super::space_remotes::owns_path(space, path))
    };

    // every word that names a repo or a path, wherever it stands (a flag's value too: `-q x/y`)
    let skip = if command == "api" { 1 } else { 2 };
    let named: Vec<&String> = args
        .iter()
        .skip(skip)
        .filter(|arg| !arg.starts_with('-') && arg.contains('/'))
        .collect();

    let refused = |what: &str| {
        Err(match space {
            Some(space) => format!(
                "gh {command} {what} refused: only a repo of a GitHub owner of space {}",
                space.name
            ),
            None => format!(
                "gh {command} {what}: only this checkout's repo ({})",
                repo.unwrap_or("0 GitHub remote")
            ),
        })
    };

    if let Some(arg) = named.iter().find(|arg| !own(arg)) {
        return refused(arg);
    }

    // `gh api user`: the token owner's login (a signer, a PR author check), a GET of 0 repo
    let user = args.get(1).is_some_and(|path| path.trim_start_matches('/') == "user");

    // `gh api graphql`, a path with 0 `/`: never a REST path of the own repo
    if command == "api" && named.is_empty() && !user {
        return refused(args.get(1).map_or("", String::as_str));
    }

    // `gh repo view NAME`: gh reads NAME as the token owner's repo `<user>/NAME`
    if command == "repo"
        && let Some(bare) = bare_repo_name(args.get(2..).unwrap_or_default())
    {
        return refused(bare);
    }

    Ok(())
}

/// Flags of `gh repo view` that take the next word as their value.
const REPO_VALUE_FLAGS: [&str; 5] = ["--json", "--jq", "-q", "--branch", "-b"];

/// The first word of ARGS that names a repo with 0 `/`: not a flag, not a flag's value.
fn bare_repo_name(args: &[String]) -> Option<&str> {
    args.iter()
        .enumerate()
        .find(|(i, arg)| {
            let value = *i > 0 && REPO_VALUE_FLAGS.contains(&args[i - 1].as_str());

            !arg.starts_with('-') && !arg.contains('/') && !value
        })
        .map(|(_, arg)| arg.as_str())
}

/// `owner/name` of a GitHub remote URL (`git@github.com:o/r.git`, `https://github.com/o/r`).
pub(crate) fn github_repo(url: &str) -> Option<String> {
    let path = url
        .trim()
        .strip_prefix("git@github.com:")
        .or_else(|| url.trim().split_once("github.com/").map(|(_, path)| path))?;
    let path = path.trim_end_matches('/').trim_end_matches(".git");

    (path.split('/').count() == 2 && !path.starts_with('/')).then(|| path.to_string())
}

/// ARG of gh's COMMAND is a refused flag: a long one of `GH_REFUSED`, a short one (alone or in
/// a group) of `gh_short_refused`; or a URL (`gh pr comment https://github.com/other/repo/…`
/// reaches another repo, `--repo` refused or not).
fn gh_refused(command: &str, arg: &str) -> bool {
    if arg.contains("://") || arg.starts_with("github.com/") {
        return true;
    }

    if let Some(long) = arg.strip_prefix("--") {
        let name = format!("--{}", long.split('=').next().unwrap_or_default());

        return GH_REFUSED.contains(&name.as_str());
    }

    arg.strip_prefix('-')
        .is_some_and(|short| short.chars().any(|letter| gh_short_refused(command).contains(letter)))
}

/// ARG names the long option FLAG: in full, with `=value`, or as a unique prefix git takes
/// (`--fil` for `--file`).
pub(crate) fn names_option(arg: &str, flag: &str) -> bool {
    if arg == flag || arg.starts_with(&format!("{flag}=")) {
        return true;
    }

    let Some(name) = arg
        .strip_prefix("--")
        .map(|long| long.split('=').next().unwrap_or_default())
    else {
        return false;
    };

    name.len() >= 2 && flag.strip_prefix("--").is_some_and(|full| full.starts_with(name))
}

#[cfg(test)]
#[path = "remote_rules_tests.rs"]
mod tests;
