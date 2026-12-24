//! `git config` and `git remote` reads run in the sandbox: the host would refuse them outside the thread's checkouts.

use std::ffi::OsString;

/// `git config` options that read or shape the output, without a value.
const CONFIG_PLAIN: [&str; 30] = [
    "--get",
    "--get-all",
    "--get-regexp",
    "--get-urlmatch",
    "--get-color",
    "--get-colorbool",
    "--list",
    "-l",
    "--local",
    "--worktree",
    "--global",
    "--system",
    "--null",
    "-z",
    "--name-only",
    "--show-origin",
    "--show-scope",
    "--includes",
    "--no-includes",
    "--bool",
    "--int",
    "--bool-or-int",
    "--path",
    "--expiry-date",
    "--all",
    "--regexp",
    "--fixed-value",
    "--show-names",
    "--no-show-names",
    "--no-type",
];

/// `git config` options with a value, as `--x=V` or `--x V`.
const CONFIG_VALUED: [&str; 7] = ["--type", "--default", "--value", "--url", "--file", "-f", "--blob"];

/// `git config` options that make a call a read.
const CONFIG_READS: [&str; 8] = [
    "--get",
    "--get-all",
    "--get-regexp",
    "--get-urlmatch",
    "--get-color",
    "--get-colorbool",
    "--list",
    "-l",
];

/// COMMAND (subcommand first) reads config only: it runs in the sandbox.
pub(crate) fn local_read(command: &[OsString]) -> bool {
    let Some((sub, rest)) = command.split_first() else {
        return false;
    };

    let words: Vec<String> = rest.iter().map(|arg| arg.to_string_lossy().into_owned()).collect();

    match sub.to_string_lossy().as_ref() {
        "config" => config_read(&words),
        "remote" => remote_read(&words),
        _ => false,
    }
}

/// `git config WORDS` reads: only known options, and a read option, a `get` / `list` action or 1 key alone.
fn config_read(words: &[String]) -> bool {
    let mut names = Vec::new();
    let mut options = Vec::new();
    let mut rest = words.iter();

    while let Some(word) = rest.next() {
        if !word.starts_with('-') {
            names.push(word.as_str());
            continue;
        }

        let flag = word.split_once('=').map_or(word.as_str(), |(flag, _)| flag);
        let valued = CONFIG_VALUED.contains(&flag);

        // a valued option's value: the next word, unless `--x=V`
        let value_missing = valued && !word.contains('=') && rest.next().is_none();
        if value_missing || !valued && !CONFIG_PLAIN.contains(&flag) {
            return false;
        }

        options.push(flag);
    }

    options.iter().any(|flag| CONFIG_READS.contains(flag))
        || matches!(names.first(), Some(&("get" | "list")))
        || names.len() == 1 && !matches!(names.first(), Some(&("set" | "unset" | "edit")))
}

/// `git remote WORDS` reads: a listing or `get-url`. `show` without `-n` reaches the remote: host.
fn remote_read(words: &[String]) -> bool {
    let action = words.iter().find(|word| !word.starts_with('-')).map(String::as_str);

    match action {
        None => words.iter().all(|word| matches!(word.as_str(), "-v" | "--verbose")),
        Some("get-url") => true,
        Some("show") => words.iter().any(|word| word == "-n"),
        Some(_) => false,
    }
}

#[cfg(test)]
#[path = "shim_reads_tests.rs"]
mod tests;
