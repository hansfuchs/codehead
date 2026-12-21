#![recursion_limit = "256"]
//! codehead: pick notes, write the task, then work the thread with its agents in this terminal.

mod domain;
mod engine;
mod features;
mod infra;
#[cfg(test)]
mod perf;
mod screens;
mod ui;

use std::path::Path;

use crate::infra::terminal::fail;
use crate::screens::application::Args;

fn parse() -> Args {
    let mut args = Args::default();
    let mut it = std::env::args().skip(1);
    let mut rest = Vec::new();

    while let Some(arg) = it.next() {
        parse_option(&mut args, &mut it, &mut rest, arg);
    }

    args.title = rest.join(" ");

    args
}

/// `--kill-hosts`: stop every thread host, 1 line per host. Exit 1: a host did not end.
fn kill_hosts() -> ! {
    let out = engine::client::stop_all(std::time::Duration::from_secs(10));

    if out.is_empty() {
        println!("0 hosts run");
        std::process::exit(0)
    }

    for (id, error) in &out {
        let title = engine::store::load(id).map_or_default(|thread| thread.title);

        match error {
            None => println!("stopped  {id}  {title}"),
            Some(error) => println!("failed   {id}  {title}: {error}"),
        }
    }

    let failed = out.iter().filter(|(_, error)| error.is_some()).count();

    println!("{} of {} hosts stopped", out.len() - failed, out.len());

    std::process::exit(i32::from(failed != 0))
}

// ---------- terminal ----------

// ---------- threads ----------

/// Claude Code leaves the Artifact tools (web artifacts on claude.ai) out of SDK sessions, and
/// codehead runs its agents as SDK sessions: $`CLAUDE_CODE_ARTIFACT=1` puts them back. Set here, for
/// every session codehead starts (hosts and agents inherit it). A value set by the person stays.
fn enable_artifacts() {
    if std::env::var_os("CLAUDE_CODE_ARTIFACT").is_none() {
        // SAFETY: the 1st statement of main, 0 other threads yet.
        unsafe { std::env::set_var("CLAUDE_CODE_ARTIFACT", "1") };
    }
}

fn main() {
    // called as `git` (the shim on the agents' PATH): the push lock, then the real git
    if std::env::args_os()
        .next()
        .is_some_and(|arg0| Path::new(&arg0).file_name().is_some_and(|name| name == "git"))
    {
        crate::infra::pushlock::shim_main();
    }

    // called as `gh` (the shim): in the sandbox, PR calls go to the host
    if std::env::args_os()
        .next()
        .is_some_and(|arg0| Path::new(&arg0).file_name().is_some_and(|name| name == "gh"))
    {
        crate::infra::shim_forward::gh_main();
    }

    // called as cargo, just, …: the real program, how it ended noted for the chat
    if let Some(name) = std::env::args_os()
        .next()
        .and_then(|arg0| {
            Path::new(&arg0)
                .file_name()
                .and_then(|name| name.to_str())
                .map(String::from)
        })
        .filter(|name| crate::infra::stand_in::PROGRAMS.contains(&name.as_str()))
    {
        crate::infra::stand_in::main(&name);
    }

    // the proxy bridge inside a sandbox with 0 network: before any write to the data dir
    if std::env::args().nth(1).as_deref() == Some("sandbox-bridge") {
        let args: Vec<String> = std::env::args().skip(2).collect();

        crate::infra::sandbox::bridge_main(&args);
    }

    // every git of this process and its children: 0 program of an agent's repo runs
    crate::infra::git::guard_process();

    // the file watcher's FSEvents roots: a GUI terminal's 256 fds close the tty
    crate::infra::open_files::raise_limit();
    engine::trace("main");

    // the build agents run (its dir made once), old builds 0 live host runs gone
    if !crate::infra::shim_forward::sandboxed() {
        engine::build::sweep(&engine::build::in_use());
        engine::store::log_migration::run();

        std::thread::spawn(|| {
            domain::threads::sweep_bench_checkouts();
            domain::threads::sweep_orphan_subs();
        });
    }

    enable_artifacts();
    sub();

    // the palette before any screen (`--cost` draws in parse); a broken file fails in start
    let _ = crate::infra::config::load();
    let args = parse();

    if !crate::infra::terminal::present() {
        fail("needs a terminal (a script: codehead help)", 1);
    }

    crate::infra::update::spawn_check();
    crate::infra::sandbox::probe_soon();

    // a browser sign-in on the plain terminal, before the 1st screen takes it over
    engine::logins::ensure_at_start();
    crate::screens::application::start(args);
}

/// Subcommands without a screen: the thread host, the agents' MCP server, scripting.
fn sub() {
    let argv: Vec<String> = std::env::args().skip(1).collect();

    let arg = |i: usize| {
        argv.get(i)
            .cloned()
            .unwrap_or_else(|| fail(&format!("{}: argument {i} missing", argv[0]), 2))
    };

    // before the command runs: `setup --help` opened the wizard
    if matches!(argv.get(1).map(String::as_str), Some("-h" | "--help"))
        && let Some(text) = infra::usage::help_of(&argv[0])
    {
        println!("{text}");
        std::process::exit(0)
    }

    match argv.first().map(String::as_str) {
        Some("help") => infra::usage::print_help(argv.get(1).map(String::as_str)),
        Some("host") => engine::host::run(&arg(1)),
        // a remote thread: the local stand-in of its host, and the box's side of it
        Some("relay") => engine::remote::relay_main(&arg(1)),
        Some("remote") => engine::remote::box_main(&argv[1..]),
        Some("mcp") => engine::mcp::run(),
        Some("lean-code") => engine::harness::hook_main(&arg(1)),
        Some("density") => engine::density::main(&argv[1..]),
        // a server with codehead's OAuth sign-in: the agent's side (stdio), the owner's sign-in
        Some("mcp-bridge") => engine::mcp_bridge::relay_main(&arg(1)),
        Some("mcp-login") => engine::mcp_bridge::login_main(&argv[1..]),
        Some("home") => crate::infra::home_init::run(argv.get(1).map(String::as_str)),
        Some("linear-key") => crate::infra::trackers::linear_key_main(),
        Some("login-token") => engine::logins::main(&argv[1..]),
        Some("account") => engine::accounts::main(&argv[1..]),
        Some("space") => domain::spaces::main(&argv[1..]),
        Some("setup") => crate::screens::tutorial::wizard::run(argv.iter().any(|arg| arg == "--dry")),
        Some("tutorial") => crate::screens::tutorial::run(&argv[1..]),
        Some("tutor-agent") => crate::screens::tutorial::agent(&argv[1..]),
        Some("side-jobs") => engine::side_jobs::run(&argv[1..]),
        Some("tools") => crate::infra::tools::run(&argv[1..]),
        Some("ctl") => {
            // codehead ctl <thread> '<json command>': 1 command to the thread's host
            let command: serde_json::Value =
                serde_json::from_str(&arg(2)).unwrap_or_else(|error| fail(&format!("ctl: {error}"), 2));
            let thread = engine::store::load(&arg(1))
                .unwrap_or_else(|| fail(&format!("ctl: 0 threads, or more than 1, start with \"{}\"", arg(1)), 1));

            match engine::client::call(&thread.id, &command) {
                Ok(reply) => println!("{reply}"),
                Err(error) => fail(&error, 1),
            }

            std::process::exit(0)
        }
        Some(word) if argv.len() == 1 => {
            if let Some(name) = infra::usage::near_command(word) {
                fail(
                    &format!("0 command {word}: codehead {name}? a thread of that title: codehead -- {word}"),
                    2,
                )
            }
        }
        _ => {}
    }
}

fn print_token_report(id: &str) -> ! {
    match crate::domain::token_report::of_thread(id) {
        Ok(text) => print!("{text}"),
        Err(error) => fail(&error, 1),
    }

    std::process::exit(0)
}

fn parse_option(args: &mut Args, it: &mut impl Iterator<Item = String>, rest: &mut Vec<String>, arg: String) {
    match arg.as_str() {
        "-h" | "--help" => infra::usage::print_help(None),
        "-V" | "--version" => {
            println!("codehead {}", crate::infra::update::VERSION);
            std::process::exit(0)
        }
        "--update" => crate::infra::update::run(),
        "--kill-hosts" => kill_hosts(),
        "--checked" => {
            engine::checks::checked_main(&it.next().unwrap_or_else(|| fail("--checked: tree id required", 2)))
        }
        "-a" => args.agent = Some(it.next().unwrap_or_else(|| fail("-a: value required", 2))),
        "-b" => args.branch = Some(it.next().unwrap_or_else(|| fail("-b: value required", 2))),
        "-c" => args.copy = true,
        "--cost" => crate::features::cost::run(&it.next().unwrap_or_else(|| fail("--cost: thread id required", 2))),
        "--tokens" => print_token_report(&it.next().unwrap_or_else(|| fail("--tokens: thread id required", 2))),
        "--view" => args.view = Some(it.next().unwrap_or_else(|| fail("--view: thread id required", 2))),
        "-n" => args.dry = true,
        "--" => {
            rest.extend(it.by_ref());
        }
        other if other.starts_with('-') && other.len() > 1 => {
            fail(&format!("unknown option {other} · see codehead --help"), 2)
        }
        _ => rest.push(arg),
    }
}
