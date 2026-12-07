//! `git config` and `git remote` of a sandboxed agent: `.git/config` is read only in the
//! sandbox (a key like `core.fsmonitor` or `core.sshCommand` would run its program at the
//! owner's next git call, outside the sandbox). The host runs them: reads and safe keys at once,
//! every other change after the owner's yes in the thread view.

/// Keys an agent sets without an ask, exact (`*`: 1 branch name): 0 of them names a program, a
/// file or a merge option (`branch.<b>.mergeOptions -F ~/.ssh/id_ed25519` puts the key into a
/// merge commit the host makes).
const SAFE_KEYS: [&str; 9] = [
    "user.name",
    "user.email",
    "branch.*.merge",
    "branch.*.rebase",
    "branch.*.description",
    "push.default",
    "push.autosetupremote",
    "pull.rebase",
    "pull.ff",
];

/// KEY (lower case) is one of `SAFE_KEYS`.
pub(super) fn safe_key(key: &str) -> bool {
    SAFE_KEYS.iter().any(|safe| match safe.split_once(".*.") {
        Some((section, name)) => key
            .strip_prefix(&format!("{section}."))
            .and_then(|rest| rest.rsplit_once('.'))
            .is_some_and(|(branch, last)| !branch.is_empty() && last == name),
        None => key == *safe,
    })
}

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

/// `git config` options that take 0 value: any other option asks first (`--comment MSG` would
/// make MSG the word read as the key, a safe one, and the next word the key set).
const PLAIN: [&str; 21] = [
    "--add",
    "--replace-all",
    "--local",
    "--unset",
    "--unset-all",
    "--rename-section",
    "--remove-section",
    "--all",
    "--fixed-value",
    "--bool",
    "--int",
    "--bool-or-int",
    "--path",
    "--expiry-date",
    "--null",
    "-z",
    "--name-only",
    "--show-origin",
    "--show-scope",
    "--includes",
    "--no-includes",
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
    let refused = |arg: &String| {
        REFUSED
            .iter()
            .any(|flag| arg == flag || (flag.starts_with("--") && super::remote_rules::names_option(arg, flag)))
    };

    if let Some(arg) = args.iter().find(|arg| refused(arg)) {
        return Err(format!("git config {arg}: only the repo's config, 0 editor"));
    }

    let plain = |arg: &str| READS.contains(&arg) || PLAIN.contains(&arg) || arg.starts_with("--type=");

    if let Some(arg) = args.iter().find(|arg| arg.starts_with('-') && !plain(arg)) {
        return Ok(Gate::Ask(format!(
            "git config {arg}: an option codehead does not know, may change .git/config: runs outside the sandbox"
        )));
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

    if !section && safe_key(&key) {
        return Ok(Gate::Run);
    }

    Ok(Gate::Ask(format!(
        "changes .git/config ({key}): runs outside the sandbox"
    )))
}

fn remote_gate(args: &[String]) -> Gate {
    let sub = args.iter().find(|arg| !arg.starts_with('-')).map(String::as_str);

    // `show -n`: the config only; plain `show` asks the remote, and any name may lead to any
    // repo (a URL, a path, an old `.git/remotes` file) with the owner's key
    let offline = args.iter().any(|arg| arg == "-n");

    match sub {
        None | Some("get-url") => Gate::Run,
        Some("show") if offline => Gate::Run,
        Some(sub) => Gate::Ask(format!(
            "git remote {sub} reaches a remote or changes .git/config: runs outside the sandbox"
        )),
    }
}

#[cfg(test)]
#[path = "repo_config_tests.rs"]
mod tests;
