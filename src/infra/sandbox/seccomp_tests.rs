use std::os::unix::process::CommandExt;
use std::process::Command;

use super::*;

/// PROGRAM loaded into the child of COMMAND (as bwrap does), then the command runs.
fn filtered(mut command: Command) -> std::process::Output {
    let program = program();

    // SAFETY: in the child before exec: 2 prctl calls on a buffer made before the fork
    unsafe {
        command.pre_exec(move || {
            let filter = libc::sock_fprog {
                len: (program.len() / 8) as u16,
                filter: program.as_ptr().cast_mut().cast(),
            };

            if libc::prctl(libc::PR_SET_NO_NEW_PRIVS, 1, 0, 0, 0) != 0
                || libc::prctl(libc::PR_SET_SECCOMP, 2, &raw const filter) != 0
            {
                return Err(std::io::Error::last_os_error());
            }

            Ok(())
        });
    }

    command.output().unwrap()
}

/// Under the filter: ptrace, `pidfd_getfd` and a vsock socket fail with EPERM, an inet socket and files work.
#[test]
fn the_filter_denies_ptrace_and_vsock_but_not_the_rest() {
    if crate::infra::paths::which("python3").is_none() {
        return;
    }

    let script = "import ctypes, socket, os
libc = ctypes.CDLL(None, use_errno=True)
print('ptrace', libc.ptrace(0, 0, 0, 0), ctypes.get_errno())
print('pidfd_getfd', libc.syscall(438, -1, 0, 0), ctypes.get_errno())
try:
    socket.socket(40, socket.SOCK_STREAM); print('vsock ok')
except OSError as error:
    print('vsock', error.errno)
socket.socket(socket.AF_INET, socket.SOCK_STREAM); print('inet ok')
print('read', len(open('/etc/hostname').read()) >= 0)";
    let mut command = Command::new("python3");

    command.args(["-c", script]);

    let out = filtered(command);
    let text = String::from_utf8_lossy(&out.stdout);

    assert!(
        text.contains("ptrace -1 1"),
        "{text}{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(text.contains("pidfd_getfd -1 1"), "{text}");
    assert!(text.contains("vsock 1"), "{text}");
    assert!(text.contains("inet ok") && text.contains("read True"), "{text}");
}

/// The filter reaches the child at `FD`, its bytes whole.
#[test]
fn attach_hands_the_filter_to_the_child_at_its_fd() {
    let mut command = Command::new("sh");

    // `/dev/fd`: dash (Ubuntu's sh) redirects only fds 0..9
    command.args(["-c", &format!("wc -c < /dev/fd/{FD}")]);
    attach(&mut command);

    let out = command.output().unwrap();

    assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), program().len().to_string());
}

/// A start without `pre_exec` (`posix_spawn`): the filter of a `--seccomp FD` command reaches
/// the child at `FD` too; another command gets 0 fd.
#[test]
fn a_spawned_child_gets_the_filter_at_its_fd() {
    let mut command = Command::new("sh");

    command.args(["-c", &format!("wc -c < /dev/fd/{FD}"), "--seccomp", &FD.to_string()]);

    let plain = inherited(&Command::new("sh")).unwrap();
    let done = crate::infra::process::run(command, None, std::time::Duration::from_secs(5)).unwrap();

    assert!(plain.is_empty());
    assert_eq!(
        String::from_utf8_lossy(&done.stdout).trim(),
        program().len().to_string()
    );
}
