//! The real command line of each harness, built from this machine's $HOME: Linux's limits of 1
//! argument (`MAX_ARG_STRLEN`, 128 KiB) and of all arguments plus the environment (`ARG_MAX`).
//! A home with many secrets once put Claude Code's sandbox settings past the 1st (E2BIG).

use super::*;

/// Linux: the longest single argument or environment string (32 pages).
const MAX_ARG_STRLEN: usize = 128 * 1024;

fn home_inputs(home: &std::path::Path, repo: &std::path::Path) -> crate::engine::sandbox::Inputs {
    crate::engine::sandbox::Inputs {
        home: home.to_path_buf(),
        checkouts: vec![repo.to_path_buf()],
        worktrees: home.join(".local/share/codehead/worktrees"),
        codehead: vec![home.join(".config/codehead")],
        ..crate::engine::sandbox::Inputs::default()
    }
}

fn agent(harness: &str) -> crate::engine::roster::Agent {
    crate::engine::roster::Agent {
        name: "ada".into(),
        harness: harness.into(),
        ..Default::default()
    }
}

/// Every argument and environment string under `MAX_ARG_STRLEN`, all of them under `ARG_MAX`.
fn assert_under_limits(label: &str, command: &Command) {
    let arguments: Vec<usize> = std::iter::once(command.get_program())
        .chain(command.get_args())
        .map(|argument| argument.len() + 1)
        .collect();
    let mut env: std::collections::BTreeMap<String, usize> = std::env::vars_os()
        .map(|(key, value)| (key.to_string_lossy().into_owned(), key.len() + value.len() + 2))
        .collect();

    for (key, value) in command.get_envs() {
        let size = key.len() + value.map_or(0, std::ffi::OsStr::len) + 2;

        env.insert(key.to_string_lossy().into_owned(), size);
    }

    let longest = arguments.iter().chain(env.values()).max().copied().unwrap_or_default();
    let total: usize = arguments.iter().sum::<usize>() + env.values().sum::<usize>();

    // SAFETY: sysconf reads a constant of the kernel, 0 memory of ours
    let arg_max = usize::try_from(unsafe { libc::sysconf(libc::_SC_ARG_MAX) }).unwrap_or(2 * 1024 * 1024);

    assert!(longest < MAX_ARG_STRLEN, "{label}: 1 string of {longest} B");
    assert!(
        total < arg_max,
        "{label}: {total} B of arguments and environment, limit {arg_max}"
    );
}

#[test]
fn each_harness_command_from_the_real_home_stays_under_the_kernel_limits() {
    let _env_lock = crate::engine::ENV_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let home = crate::infra::config::home();
    let repo = std::env::current_dir().unwrap();
    let policy = crate::engine::sandbox::build(&home_inputs(&home, &repo));
    let backend = crate::infra::sandbox::Backend::Bwrap("/usr/bin/bwrap".into());
    let exe = std::path::Path::new("/usr/local/bin/codehead");

    for harness in ["claude", "codex", "opencode"] {
        let profile = agent(harness);
        let spec = Spec {
            agent: &profile,
            thread: "argument-limits",
            dir: &repo,
            resume: Some("session-1"),
            fork: false,
            system: "",
            exe,
            extra: &[],
            space: None,
        };
        let mut command = crate::infra::sandbox::command(&backend, &policy, harness, &repo, exe);

        if harness == "claude" {
            let native = crate::engine::sandbox::claude_sandbox(&policy)
                .map(|settings| native_settings(&spec, &settings).unwrap());

            command.args(args(&spec, serde_json::Map::new(), &[], native.as_deref()));
        }

        assert_under_limits(harness, &command);
    }

    let _ = std::fs::remove_dir_all(crate::engine::store::thread_dir("argument-limits"));
}
