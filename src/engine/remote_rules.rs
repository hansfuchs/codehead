//! Allowlists for a sandboxed agent's git: a deny list misses option prefixes and grouped short flags.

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

/// Long options with a value. An optional value (`--rebase=merges`) needs `=`: those are flags here.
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

fn table<'table>(rows: &'table [(&str, &'table [&'table str])], sub: &str) -> &'table [&'table str] {
    rows.iter().find(|(name, _)| *name == sub).map_or(&[], |(_, list)| list)
}

fn letters(rows: &[(&str, &'static str)], sub: &str) -> &'static str {
    rows.iter().find(|(name, _)| *name == sub).map_or("", |(_, list)| list)
}

/// ARGS after git's SUB, only allowed options, spelled in full. Ok: the repository operand, if any.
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

/// `owner/name` of a GitHub remote URL (`git@github.com:o/r.git`, `https://github.com/o/r`).
pub(crate) fn github_repo(url: &str) -> Option<String> {
    let path = url
        .trim()
        .strip_prefix("git@github.com:")
        .or_else(|| url.trim().split_once("github.com/").map(|(_, path)| path))?;
    let path = path.trim_end_matches('/').trim_end_matches(".git");

    (path.split('/').count() == 2 && !path.starts_with('/')).then(|| path.to_string())
}

/// In full, with `=value`, or as a unique prefix git takes (`--fil` for `--file`).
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
