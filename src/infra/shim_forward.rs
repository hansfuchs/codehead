//! Credentials stay outside the sandbox: inside it (`sandbox::MARK`), the git and gh shims send
//! the calls that need the owner's keys and tokens to the thread's host, which runs them outside
//! (`engine::remote_calls`) and checks them first. Outside a sandbox the shims run the real tools.

use std::ffi::OsString;
use std::os::unix::process::CommandExt;

/// git subcommands that reach a remote, or change `.git/config` (read only in the sandbox).
pub(crate) const GIT: [&str; 6] = ["push", "fetch", "pull", "ls-remote", "config", "remote"];

/// gh commands that run in the host (the rest: 0 token in the sandbox, gh says so).
pub(crate) const GH: [&str; 9] = [
    "pr", "issue", "run", "workflow", "search", "repo", "release", "api", "auth",
];

/// This process runs in codehead's sandbox. Tests: never (checks run inside a sandbox, a
/// test must behave the same in it as outside).
pub(crate) fn sandboxed() -> bool {
    !cfg!(test) && std::env::var_os(crate::infra::sandbox::MARK).is_some_and(|value| !value.is_empty())
}

/// TOOL's subcommand SUB goes to the host.
pub(crate) fn forwarded(tool: &str, sub: Option<&str>) -> bool {
    let list: &[&str] = if tool == "git" { &GIT } else { &GH };

    sandboxed() && sub.is_some_and(|sub| list.contains(&sub))
}

/// TOOL ARGS in the thread's host: its output here, its exit code. Never returns.
pub(crate) fn forward(tool: &str, args: &[OsString]) -> ! {
    let Some(thread) = std::env::var("CODEHEAD_THREAD").ok().filter(|text| !text.is_empty()) else {
        eprintln!("codehead: {tool} in the sandbox needs $CODEHEAD_THREAD");
        std::process::exit(1);
    };

    let cwd = std::env::current_dir().unwrap_or_default();
    let request = serde_json::json!({
        "op": "remote",
        "tool": tool,
        "args": args.iter().map(|arg| arg.to_string_lossy()).collect::<Vec<_>>(),
        "cwd": cwd,
        "agent": std::env::var("CODEHEAD_AGENT").unwrap_or_default(),
    });

    match crate::engine::client::send_within(&thread, &request, std::time::Duration::from_mins(15)) {
        Ok(reply) => {
            print!("{}", reply["stdout"].as_str().unwrap_or_default());
            eprint!("{}", reply["stderr"].as_str().unwrap_or_default());
            std::process::exit(
                reply["code"]
                    .as_i64()
                    .and_then(|code| i32::try_from(code).ok())
                    .unwrap_or(1),
            );
        }
        Err(error) => {
            eprintln!("codehead: {tool} through the host: {error}");
            std::process::exit(1);
        }
    }
}

/// The binary runs as `gh` (the shim). Never returns.
pub(crate) fn gh_main() -> ! {
    let args: Vec<OsString> = std::env::args_os().skip(1).collect();
    let sub = args.first().map(|arg| arg.to_string_lossy().into_owned());

    if forwarded("gh", sub.as_deref()) {
        match inline_bodies(&args, &mut std::io::stdin()) {
            Ok(args) => forward("gh", &args),
            Err(error) => {
                eprintln!("codehead gh shim: {error}");
                std::process::exit(1);
            }
        }
    }

    let Some(gh) = crate::infra::pushlock::real_bin("gh") else {
        eprintln!("codehead gh shim: 0 gh on PATH");
        std::process::exit(127);
    };

    if !sandboxed() {
        let error = std::process::Command::new(gh).args(&args).exec();

        eprintln!("codehead gh shim: {error}");
        std::process::exit(126);
    }

    // in the sandbox gh has 0 login: a failed call says which ones have the owner's
    let code = std::process::Command::new(gh)
        .args(&args)
        .status()
        .map_or(127, |status| status.code().unwrap_or(1));

    if code != 0 {
        eprintln!(
            "codehead: gh {} ran in the sandbox, 0 login there. Through the host with the owner's login: gh {}",
            sub.unwrap_or_default(),
            GH.join(", gh ")
        );
    }

    std::process::exit(code);
}

/// gh ARGS with each body file (`--body-file F`, `--body-file=F`, `-F F` of `pr` / `issue`; `-`:
/// STDIN) read here and sent as `--body TEXT`: the shim reads what the sandbox reads, the host
/// reads 0 file of its own (it refuses `--body-file`).
pub(crate) fn inline_bodies(args: &[OsString], stdin: &mut impl std::io::Read) -> Result<Vec<OsString>, String> {
    let command = args.first().map(|arg| arg.to_string_lossy().into_owned());
    let short = matches!(command.as_deref(), Some("pr" | "issue"));
    let mut out = Vec::with_capacity(args.len());
    let mut words = args.iter();

    while let Some(arg) = words.next() {
        let text = arg.to_string_lossy();

        let file = if let Some(value) = text.strip_prefix("--body-file=") {
            Some(OsString::from(value))
        } else if text == "--body-file" || (short && text == "-F") {
            Some(words.next().cloned().ok_or_else(|| format!("{text}: 0 file named"))?)
        } else {
            None
        };

        let Some(file) = file else {
            out.push(arg.clone());
            continue;
        };

        out.push("--body".into());
        out.push(read_body(&file, stdin)?.into());
    }

    Ok(out)
}

/// The text of body file FILE (`-`: STDIN).
fn read_body(file: &std::ffi::OsStr, stdin: &mut impl std::io::Read) -> Result<String, String> {
    let mut text = String::new();

    if file == "-" {
        stdin
            .read_to_string(&mut text)
            .map_err(|error| format!("stdin: {error}"))?;
        return Ok(text);
    }

    std::fs::read_to_string(file).map_err(|error| format!("{}: {error}", file.to_string_lossy()))
}

/// git's host call ARGS (a remote call, `shim_writes`; GLOBALS: the options before the
/// subcommand) in the sandbox. A repo whose `.git/config` the sandbox writes (a test's temp
/// repo) needs 0 host: returns, the real GIT runs here. Else the host runs it in the dir `-C`
/// names. Never returns then.
pub(crate) fn git_call(git: &std::path::Path, args: &[OsString], globals: &[OsString]) {
    if config_read(&args[globals.len()..]) || config_writable(git, globals) {
        return;
    }

    forward_git(args, globals);
}

/// git ARGS (GLOBALS: the options before the subcommand) in a lefthook remotes dir of the
/// sandbox (`engine::lefthook_remotes`): a clone or checkout there runs in the host, which
/// owns the dir. Else returns.
pub(crate) fn lefthook_call(args: &[OsString], globals: &[OsString], sub: Option<&str>) {
    let dir = globals
        .chunks(2)
        .filter_map(dir_option)
        .fold(std::env::current_dir().unwrap_or_default(), |dir, next| dir.join(next));

    if sandboxed() && matches!(sub, Some("clone" | "checkout")) && in_lefthook_remotes(&dir) {
        forward_git(args, globals);
    }
}

/// DIR lies in a lefthook remotes dir (`<git-dir>/info/lefthook-remotes`).
pub(crate) fn in_lefthook_remotes(dir: &std::path::Path) -> bool {
    let names: Vec<_> = dir.components().map(std::path::Component::as_os_str).collect();

    names
        .windows(2)
        .any(|pair| pair[0] == "info" && pair[1] == "lefthook-remotes")
}

/// git ARGS in the thread's host. Never returns.
fn forward_git(args: &[OsString], globals: &[OsString]) -> ! {
    // `-C DIR` pairs only: the host runs in that dir (it takes 0 option before the subcommand)
    let dirs: Vec<&OsString> = globals.chunks(2).filter_map(|pair| dir_option(pair)).collect();

    if dirs.len() * 2 == globals.len() {
        dirs.into_iter().for_each(enter);
        forward("git", &args[globals.len()..]);
    }

    forward("git", args);
}

/// DIR as the current dir, as `git -C DIR` does. 0 such dir: git's exit code.
fn enter(dir: &OsString) {
    if let Err(error) = std::env::set_current_dir(dir) {
        eprintln!("codehead git shim: -C {}: {error}", dir.to_string_lossy());
        std::process::exit(128);
    }
}

/// PAIR is `-C DIR`: DIR.
fn dir_option(pair: &[OsString]) -> Option<&OsString> {
    match pair {
        [flag, dir] if flag == "-C" => Some(dir),
        _ => None,
    }
}

/// `git config` options that only read.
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

/// `git config` options that write.
const CONFIG_WRITES: [&str; 8] = [
    "--add",
    "--replace-all",
    "--unset",
    "--unset-all",
    "--rename-section",
    "--remove-section",
    "--edit",
    "-e",
];

/// `git config` options whose value is the next arg.
const CONFIG_VALUES: [&str; 6] = ["--file", "-f", "--blob", "--type", "--default", "--comment"];

/// COMMAND (subcommand first) is a `git config` that only reads: the sandbox reads every
/// `.git/config`, 0 host needed (a tool's worktree, local CI's slots, is 0 thread checkout).
/// A write runs in the host, which checks it.
fn config_read(command: &[OsString]) -> bool {
    let Some((sub, rest)) = command.split_first() else {
        return false;
    };

    let words: Vec<std::borrow::Cow<str>> = rest.iter().map(|arg| arg.to_string_lossy()).collect();
    let option = |names: &[&str]| words.iter().any(|word| names.contains(&word.as_ref()));

    if sub != "config" || option(&CONFIG_WRITES) {
        return false;
    }

    // the plain form: `git config NAME` reads, `git config NAME VALUE` writes
    let mut positional = Vec::new();
    let mut values = words.iter();

    while let Some(word) = values.next() {
        if CONFIG_VALUES.contains(&word.as_ref()) {
            values.next();
        } else if !word.starts_with('-') {
            positional.push(word.as_ref());
        }
    }

    option(&CONFIG_READS) || matches!(positional.as_slice(), ["get" | "list", ..] | [_])
}

/// The repo of GLOBALS (`-C`, `--git-dir`) has a `.git/config` this process may write: the
/// sandbox's own repo (a temp one), never a thread's checkout (read only there). Opened for
/// append, 0 byte written.
fn config_writable(git: &std::path::Path, globals: &[OsString]) -> bool {
    let output = std::process::Command::new(git)
        .args(globals)
        .args(["rev-parse", "--path-format=absolute", "--git-common-dir"])
        .stdin(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .output();

    let Some(common) = output
        .ok()
        .filter(|output| output.status.success())
        .map(|output| String::from_utf8_lossy(&output.stdout).trim().to_string())
        .filter(|path| !path.is_empty())
    else {
        return false;
    };

    std::fs::OpenOptions::new()
        .append(true)
        .open(std::path::Path::new(&common).join("config"))
        .is_ok()
}

#[cfg(test)]
#[path = "shim_forward_tests.rs"]
mod tests;
