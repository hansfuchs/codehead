//! Allowlists for a sandboxed agent's gh, read as gh reads its flags: 1 unknown flag would hide the next word.

use crate::domain::spaces::Space;

/// gh command, action, its allowed flags: `s/name` or `name`, with `=` when the flag takes a value.
/// Reads, and writes the owner expects (a pull request, a comment). 0 flag that reads a host file, deletes, merges,
/// runs CI, opens a browser, sends elsewhere or prints the token; 0 template (`env` in it).
const GH_ACTIONS: [(&str, &str, &str); 22] = [
    ("pr", "view", "c/comments"),
    (
        "pr",
        "list",
        "app= a/assignee= A/author= B/base= d/draft H/head= l/label= L/limit= S/search= s/state=",
    ),
    ("pr", "status", "c/conflict-status"),
    ("pr", "checks", "fail-fast i/interval= required watch"),
    ("pr", "diff", "color= e/exclude= name-only patch"),
    (
        "pr",
        "create",
        "a/assignee= B/base= b/body= d/draft dry-run f/fill fill-first fill-verbose H/head= l/label= m/milestone= \
         no-maintainer-edit p/project= r/reviewer= t/title=",
    ),
    ("pr", "comment", "b/body= create-if-none edit-last"),
    (
        "pr",
        "edit",
        "add-assignee= add-label= add-project= add-reviewer= remove-assignee= remove-label= remove-project= \
         remove-reviewer= remove-milestone B/base= b/body= m/milestone= t/title=",
    ),
    ("pr", "ready", "undo"),
    ("issue", "view", "c/comments"),
    (
        "issue",
        "list",
        "app= a/assignee= A/author= l/label= L/limit= mention= m/milestone= S/search= s/state= type=",
    ),
    ("issue", "status", ""),
    (
        "issue",
        "create",
        "a/assignee= blocked-by= blocking= b/body= l/label= m/milestone= parent= p/project= t/title= type=",
    ),
    ("issue", "comment", "b/body= create-if-none edit-last"),
    ("run", "view", "a/attempt= exit-status j/job= log log-failed v/verbose"),
    (
        "run",
        "list",
        "a/all b/branch= c/commit= created= e/event= L/limit= s/status= u/user= w/workflow=",
    ),
    ("run", "watch", "compact exit-status i/interval="),
    ("workflow", "view", "r/ref= y/yaml"),
    ("workflow", "list", "a/all L/limit="),
    ("repo", "view", "b/branch="),
    ("release", "view", ""),
    (
        "release",
        "list",
        "exclude-drafts exclude-pre-releases L/limit= O/order=",
    ),
];

/// `gh api`: GET only, so 0 method, field, header or input flag.
const API_FLAGS: &str = "i/include q/jq= paginate slurp silent cache= h/help";

/// Flags of each action of `GH_ACTIONS`.
const COMMON_FLAGS: &str = "q/jq= json= h/help";

/// 1 flag gh reads (its full name) and its value.
type Flag = (&'static str, Option<String>);

/// gh's ARGS as gh reads them.
#[derive(Debug, Default, PartialEq, Eq)]
struct Parsed {
    flags: Vec<Flag>,
    operands: Vec<String>,
}

/// 1 word of a flag list: its letter, its name, whether it takes a value.
fn flag_of(word: &'static str) -> (Option<char>, &'static str, bool) {
    let name = word.trim_end_matches('=');
    let (letter, name) = name
        .split_once('/')
        .map_or((None, name), |(letter, name)| (letter.chars().next(), name));

    (letter, name, word.ends_with('='))
}

/// WORDS with the flags LISTS. Err: the flag gh would read that is in none of them.
fn parse(words: &[String], lists: &[&'static str]) -> Result<Parsed, String> {
    let known: Vec<_> = lists
        .iter()
        .flat_map(|list| list.split_whitespace())
        .map(flag_of)
        .collect();
    let mut parsed = Parsed::default();
    let mut words = words.iter();

    while let Some(word) = words.next() {
        if word == "--" {
            parsed.operands.extend(words.by_ref().cloned());
        } else if let Some(long) = word.strip_prefix("--") {
            let (name, value) = long
                .split_once('=')
                .map_or((long, None), |(name, value)| (name, Some(value.to_string())));
            let &(_, name, valued) = known
                .iter()
                .find(|(_, known, _)| *known == name)
                .ok_or_else(|| format!("--{name}"))?;
            let value = value.or_else(|| valued.then(|| words.next().cloned()).flatten());

            parsed.flags.push((name, value));
        } else if word.len() > 1 && word.starts_with('-') {
            parsed.flags.extend(short_flags(&word[1..], &known, &mut words)?);
        } else {
            parsed.operands.push(word.clone());
        }
    }

    Ok(parsed)
}

/// GROUP (`-abVALUE` less the `-`): a letter with a value takes the rest of the group, else the next of WORDS.
fn short_flags<'word>(
    group: &str,
    known: &[(Option<char>, &'static str, bool)],
    words: &mut impl Iterator<Item = &'word String>,
) -> Result<Vec<Flag>, String> {
    let mut flags = Vec::new();
    let mut letters = group.chars();

    while let Some(letter) = letters.next() {
        let &(_, name, valued) = known
            .iter()
            .find(|(known, _, _)| *known == Some(letter))
            .ok_or_else(|| format!("-{letter}"))?;
        let rest = letters.as_str();

        // `-d=false`: gh takes a value after `=` for each flag
        let value = match rest.strip_prefix('=').filter(|value| !value.is_empty()) {
            Some(value) => Some(value.to_string()),
            None if !valued => None,
            None if rest.is_empty() => words.next().cloned(),
            None => Some(rest.to_string()),
        };

        let last = valued || value.is_some();

        flags.push((name, value));

        if last {
            break;
        }
    }

    Ok(flags)
}

/// An action of `GH_ACTIONS` with allowed flags only, on REPO. A thread of SPACE reaches the repos of its owners too.
pub(crate) fn check_gh(args: &[String], repo: Option<&str>, space: Option<&Space>) -> Result<(), String> {
    let command = args.first().map_or_default(String::as_str);
    let action = args.get(1).map_or_default(String::as_str);
    let refused = |what: &str| format!("gh {command} {what}: not run by the host");

    // the login check agents run before a PR: masked token, 0 flag (`--show-token`, `--json` + `--jq`)
    if command == "auth" {
        let status = args.len() == 2 && action == "status";

        return status.then_some(()).ok_or_else(|| refused(&args[1..].join(" ")));
    }

    let (words, own, named) = if command == "api" {
        (&args[1..], API_FLAGS, "")
    } else {
        let (own, named) = action_flags(command, action, space)?;

        (&args[2..], own, named)
    };

    let common = if command == "api" { "" } else { COMMON_FLAGS };
    let parsed = parse(words, &[own, common, named]).map_err(|flag| refused(&flag))?;

    for (name, value) in &parsed.flags {
        let value = value.as_deref().unwrap_or_default();
        if !value_allowed(command, name, value, space)? {
            return Err(refused(&format!("--{name} {value}")));
        }
    }

    check_operands(command, &parsed.operands, repo, space)
}

/// The flags of ACTION, and the one that names a repo (a space's thread only). Err: 0 such action.
fn action_flags(command: &str, action: &str, space: Option<&Space>) -> Result<(&'static str, &'static str), String> {
    let actions: Vec<&str> = GH_ACTIONS
        .iter()
        .filter(|(name, ..)| *name == command)
        .map(|(_, action, _)| *action)
        .collect();
    if actions.is_empty() {
        return Err(format!("gh {command}: not run by the host"));
    }

    let (.., flags) = GH_ACTIONS
        .iter()
        .find(|(name, known, _)| *name == command && *known == action)
        .ok_or_else(|| {
            format!(
                "gh {command} {action}: not run by the host (only {})",
                actions.join(", ")
            )
        })?;

    let repo = if space.is_some() && command != "repo" {
        "R/repo="
    } else {
        ""
    };

    Ok((flags, repo))
}

/// The value of flag NAME reaches 0 other repo and 0 env. Err: a repo SPACE's owners do not own.
fn value_allowed(command: &str, name: &str, value: &str, space: Option<&Space>) -> Result<bool, String> {
    Ok(match name {
        // the agent's own text: it can start with `-` or hold `://`
        "title" | "body" => true,
        "jq" => !reads_env(value),
        "repo" => {
            if let Some(space) = space {
                super::space_remotes::check_repo_flag(command, value, space)?;
            }

            space.is_some()
        }
        _ => !names_url(value) && !searches_elsewhere(value),
    })
}

/// The jq FILTER names gh's own env (`env.GH_TOKEN`, `$ENV`): the token in it. jq has 0 other name for it.
fn reads_env(filter: &str) -> bool {
    filter
        .split(|letter: char| !letter.is_ascii_alphanumeric() && letter != '_')
        .any(|word| matches!(word, "env" | "ENV"))
}

/// A URL reaches another repo without `--repo`.
fn names_url(word: &str) -> bool {
    word.contains("://") || word.starts_with("github.com/")
}

/// A search qualifier (`repo:o/r`, `org:o`, `user:u`) adds other repos to `gh pr list --search`.
fn searches_elsewhere(value: &str) -> bool {
    let value = value.to_lowercase();

    ["repo:", "org:", "user:"].iter().any(|qualifier| {
        value.match_indices(qualifier).any(|(at, _)| {
            !value[..at].ends_with(|letter: char| letter.is_alphanumeric() || matches!(letter, '-' | '_'))
        })
    })
}

/// OPERANDS name this checkout's REPO or 1 of SPACE's owners.
fn check_operands(command: &str, operands: &[String], repo: Option<&str>, space: Option<&Space>) -> Result<(), String> {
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

    if !matches!(command, "api" | "repo") {
        // `o/r#1` is an issue of another repo
        let elsewhere = |word: &&String| names_url(word) || (word.contains('/') && word.contains('#'));

        return operands.iter().find(elsewhere).map_or(Ok(()), |word| refused(word));
    }

    // `gh api graphql`, `gh repo view NAME` (gh reads NAME as the token owner's repo): 0 `/`, never the own repo
    match operands.iter().find(|path| !own_path(command, path, repo, space)) {
        Some(path) => refused(path),
        None if command == "api" && operands.is_empty() => refused(""),
        None => Ok(()),
    }
}

/// PATH is of REPO, of an owner of SPACE, or (gh api) the token owner's login or a user's public keys (0 repo).
fn own_path(command: &str, path: &str, repo: Option<&str>, space: Option<&Space>) -> bool {
    let path = path.trim_start_matches('/');
    if path.contains("..") || path.to_lowercase().contains("%2e") {
        return false;
    }

    let of_repo = repo.is_some_and(|repo| {
        path == repo || path == format!("repos/{repo}") || path.starts_with(&format!("repos/{repo}/"))
    });

    of_repo
        || (command == "api" && (path == "user" || public_keys(path)))
        || space.is_some_and(|space| super::space_remotes::owns_path(space, path))
}

/// PATH is a user's public keys: `users/LOGIN/keys`, `users/LOGIN/ssh_signing_keys`.
fn public_keys(path: &str) -> bool {
    let parts: Vec<&str> = path.split('/').collect();

    matches!(parts.as_slice(), ["users", login, "keys" | "ssh_signing_keys"] if !login.is_empty())
}

#[cfg(test)]
#[path = "gh_rules_tests.rs"]
mod tests;
