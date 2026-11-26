//! `git config` and `git remote` of a sandboxed agent: `.git/config` is read only in the
//! sandbox (a key like `core.fsmonitor` or `core.sshCommand` would run its program at the
//! owner's next git call, outside the sandbox). The host runs them: reads and safe keys at once,
//! every other change after the owner's yes in the thread view.

/// Keys an agent sets without an ask: 0 of them names a program.
const SAFE_KEYS: [&str; 4] = ["user.", "branch.", "push.", "pull."];

/// `git config` options that read.
const READS: [&str; 8] = [
    "--get",
    "--get-all",
    "--get-regexp",
    "--get-urlmatch",
    "--get-color",
    "--get-colorbool",
    "--list",
    "-l",
];

/// `git config` options that leave the repo's config (or open an editor).
const REFUSED: [&str; 7] = ["--global", "--system", "--file", "-f", "--blob", "--edit", "-e"];

/// What the host does with a call.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Gate {
    Run,
    /// After the owner's yes: why it asks.
    Ask(String),
}

/// ARGS (`config …` or `remote …`, the subcommand first) → its gate. Err: never run.
pub(crate) fn gate(args: &[String]) -> Result<Gate, String> {
    match args.split_first() {
        Some((sub, rest)) if sub == "config" => config_gate(rest),
        Some((sub, rest)) if sub == "remote" => Ok(remote_gate(rest)),
        _ => Err("git: 0 config or remote call".into()),
    }
}

fn config_gate(args: &[String]) -> Result<Gate, String> {
    if let Some(arg) = args.iter().find(|arg| REFUSED.contains(&arg.as_str())) {
        return Err(format!("git config {arg}: only the repo's config, 0 editor"));
    }

    let words: Vec<&str> = args
        .iter()
        .map(String::as_str)
        .filter(|arg| !arg.starts_with('-'))
        .collect();

    let reads = args.iter().any(|arg| READS.contains(&arg.as_str()))
        || matches!(words.first(), Some(&("get" | "list")))
        || words.len() == 1
            && !args
                .iter()
                .any(|arg| arg.starts_with("--unset") || arg.ends_with("-section"));

    if reads {
        return Ok(Gate::Run);
    }

    let key = words
        .iter()
        .find(|word| !matches!(**word, "set" | "unset" | "rename-section" | "remove-section"))
        .map_or_default(|key| key.to_ascii_lowercase());

    let section = args.iter().any(|arg| arg.ends_with("-section"))
        || words.first().is_some_and(|word| word.ends_with("-section"));

    if !section && SAFE_KEYS.iter().any(|prefix| key.starts_with(prefix)) {
        return Ok(Gate::Run);
    }

    Ok(Gate::Ask(format!(
        "changes .git/config ({key}): runs outside the sandbox"
    )))
}

fn remote_gate(args: &[String]) -> Gate {
    let sub = args.iter().find(|arg| !arg.starts_with('-')).map(String::as_str);

    match sub {
        None | Some("show" | "get-url") => Gate::Run,
        Some(sub) => Gate::Ask(format!(
            "git remote {sub} changes .git/config: runs outside the sandbox"
        )),
    }
}

#[cfg(test)]
#[path = "repo_config_tests.rs"]
mod tests;
