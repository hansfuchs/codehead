//! Credentials stay outside the sandbox: inside it (`sandbox::MARK`), the git and gh shims send
//! the calls that need the owner's keys and tokens to the thread's host, which runs them outside
//! (`engine::remote_calls`) and checks them first. Outside a sandbox the shims run the real tools.

use std::ffi::OsString;
use std::os::unix::process::CommandExt;

/// git subcommands that reach a remote, or change `.git/config` (read only in the sandbox).
pub(crate) const GIT: [&str; 6] = ["push", "fetch", "pull", "ls-remote", "config", "remote"];

/// gh commands that run in the host (the rest: 0 token in the sandbox, gh says so).
pub(crate) const GH: [&str; 8] = ["pr", "issue", "run", "workflow", "search", "repo", "release", "api"];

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
        forward("gh", &args);
    }

    let Some(gh) = crate::infra::pushlock::real_bin("gh") else {
        eprintln!("codehead gh shim: 0 gh on PATH");
        std::process::exit(127);
    };

    let error = std::process::Command::new(gh).args(&args).exec();

    eprintln!("codehead gh shim: {error}");
    std::process::exit(126);
}
