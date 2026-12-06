use std::process::Command;
use std::time::Duration;

use super::{Stream, spawn, try_wait, wait};
use crate::infra::process::run;

fn output(command: Command) -> String {
    let done = run(command, None, Duration::from_secs(5)).unwrap();

    assert!(done.success(), "{}", String::from_utf8_lossy(&done.stderr));
    String::from_utf8_lossy(&done.stdout).into_owned()
}

/// The child leads its own session and group, 0 terminal: an ssh passphrase prompt fails at
/// once.
#[test]
fn the_child_leads_a_session_without_a_terminal() {
    let mut command = Command::new("sh");

    // 0 `ps`: a setuid binary, refused in a sandbox. `true`, not `:`: a failed redirect of a
    // special builtin ends a POSIX sh
    command.args(["-c", "if true < /dev/tty; then exit 9; fi; sleep 0.3"]);
    let pid = spawn(&command, &[Stream::Null, Stream::Null, Stream::Null]).unwrap();
    let raw = libc::pid_t::try_from(pid).unwrap();

    // SAFETY: getsid(2) and getpgid(2) on a child of this process; 0 memory is touched.
    let (session, group) = unsafe { (libc::getsid(raw), libc::getpgid(raw)) };
    let status = wait(pid).unwrap();

    assert_eq!(session, raw, "the child leads its session");
    assert_eq!(group, raw, "the child leads its group");
    assert_eq!(status.code(), Some(0), "0 terminal");
}

/// The command's env changes, its dir and its PATH (the child's, not this process's) apply.
#[test]
fn env_changes_dir_and_path_apply() {
    let base = std::env::temp_dir().join(format!("ch-spawn-{}", std::process::id()));
    let bin = base.join("bin");

    std::fs::create_dir_all(&bin).unwrap();
    std::fs::write(bin.join("hello-tool"), "#!/bin/sh\necho tool \"$@\"\n").unwrap();
    std::fs::set_permissions(
        bin.join("hello-tool"),
        std::os::unix::fs::PermissionsExt::from_mode(0o755),
    )
    .unwrap();

    let mut env = Command::new("sh");

    env.args(["-c", "echo \"$CH_SET ${CH_GONE-unset}\"; pwd -P"])
        .env("CH_SET", "1")
        .env_remove("CH_GONE")
        .current_dir(&base);
    let mut tool = Command::new("hello-tool");

    tool.arg("x").env("PATH", &bin);

    let base = crate::infra::watch::canon(&base);
    let env = output(env);
    let tool = output(tool);

    assert_eq!(env, format!("1 unset\n{}\n", base.display()));
    assert_eq!(tool, "tool x\n");

    std::fs::remove_dir_all(&base).unwrap();
}

/// SIGPIPE at its default in the child: a writer into a closed pipe ends quietly.
#[test]
fn a_closed_pipe_ends_the_writer_quietly() {
    let mut command = Command::new("sh");

    command.args(["-c", "yes | head -n 1"]);

    let done = run(command, None, Duration::from_secs(5)).unwrap();

    assert_eq!(done.stdout, b"y\n");
    assert_eq!(String::from_utf8_lossy(&done.stderr), "");
}

/// A missing program: an error, 0 child; a started one: running, then its status.
#[test]
fn a_missing_program_fails_a_started_one_ends_with_its_code() {
    let missing = spawn(
        &Command::new("ch-no-such-tool"),
        &[Stream::Null, Stream::Null, Stream::Null],
    );
    let mut command = Command::new("sh");

    command.args(["-c", "sleep 0.2; exit 3"]);
    let pid = spawn(&command, &[Stream::Null, Stream::Null, Stream::Null]).unwrap();
    let running = try_wait(pid).unwrap();
    let status = wait(pid).unwrap();

    assert!(missing.is_err_and(|error| error.contains("ch-no-such-tool")));
    assert!(running.is_none());
    assert_eq!(status.code(), Some(3));
}
