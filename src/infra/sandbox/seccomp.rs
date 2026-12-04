//! A seccomp filter for every bubblewrap sandbox (`--seccomp`): system calls an agent's code
//! never needs and that reach past the sandbox's file rules or into the kernel's rarer paths
//! fail with EPERM: `ptrace` and `process_vm_*` (another process's memory), `io_uring_*` (a
//! second path for file and network calls), the kernel keyring, `bpf`, `userfaultfd`,
//! `perf_event_open`, `kexec_*`, `pidfd_getfd`, `process_madvise`, and `socket(AF_VSOCK)` (the
//! host side of a VM). A foreign architecture (32-bit calls on `x86_64`, x32) fails whole.

use std::os::fd::{FromRawFd, OwnedFd};
use std::os::unix::process::CommandExt;
use std::process::Command;
use std::sync::OnceLock;

/// The file descriptor bwrap reads the filter from in the child (`--seccomp`).
pub(super) const FD: i32 = 200;

const LD_W_ABS: u16 = 0x20;
const JEQ: u16 = 0x15;
const JGE: u16 = 0x35;
const RET: u16 = 0x06;
const ALLOW: u32 = 0x7fff_0000;
const DENY: u32 = 0x0005_0000 | libc::EPERM as u32;
const AF_VSOCK: u32 = 40;
/// `seccomp_data`: `nr` at 0, `arch` at 4, `args[0]` (its low half) at 16.
const NR: u32 = 0;
const ARCH: u32 = 4;
const ARG0: u32 = 16;
/// x32 system calls on `x86_64` carry this bit.
const X32_BIT: u32 = 0x4000_0000;

#[cfg(target_arch = "x86_64")]
const NATIVE: u32 = 0xC000_003E;
#[cfg(target_arch = "x86_64")]
const SOCKET: u32 = 41;
/// `ptrace`, `process_vm_readv`, `process_vm_writev`, `io_uring_setup`, `io_uring_enter`,
/// `io_uring_register`, `add_key`, `request_key`, `keyctl`, `bpf`, `userfaultfd`,
/// `perf_event_open`, `kexec_load`, `kexec_file_load`, `pidfd_getfd` (another process's fd),
/// `process_madvise`.
#[cfg(target_arch = "x86_64")]
const DENIED: [u32; 16] = [
    101, 310, 311, 425, 426, 427, 248, 249, 250, 321, 323, 298, 246, 320, 438, 440,
];

#[cfg(target_arch = "aarch64")]
const NATIVE: u32 = 0xC000_00B7;
#[cfg(target_arch = "aarch64")]
const SOCKET: u32 = 198;
#[cfg(target_arch = "aarch64")]
const DENIED: [u32; 16] = [
    117, 270, 271, 425, 426, 427, 217, 218, 219, 280, 282, 241, 104, 294, 438, 440,
];

/// Where a jump goes.
#[derive(Clone, Copy)]
enum To {
    Next,
    Deny,
    Socket,
}

/// The filter as BPF: 8 bytes per instruction (code, jt, jf, k; little endian).
pub(crate) fn program() -> &'static [u8] {
    static PROGRAM: OnceLock<Vec<u8>> = OnceLock::new();

    PROGRAM.get_or_init(build)
}

fn build() -> Vec<u8> {
    let mut steps: Vec<(u16, To, To, u32)> = vec![
        (LD_W_ABS, To::Next, To::Next, ARCH),
        (JEQ, To::Next, To::Deny, NATIVE),
        (LD_W_ABS, To::Next, To::Next, NR),
    ];

    if cfg!(target_arch = "x86_64") {
        steps.push((JGE, To::Deny, To::Next, X32_BIT));
    }

    steps.extend(DENIED.map(|number| (JEQ, To::Deny, To::Next, number)));
    steps.push((JEQ, To::Socket, To::Next, SOCKET));
    steps.push((RET, To::Next, To::Next, ALLOW));

    // `socket`: its family; BPF jumps only forward, so the deny step comes last
    let socket = steps.len();

    steps.push((LD_W_ABS, To::Next, To::Next, ARG0));
    steps.push((JEQ, To::Deny, To::Next, AF_VSOCK));
    steps.push((RET, To::Next, To::Next, ALLOW));

    let deny = steps.len();

    steps.push((RET, To::Next, To::Next, DENY));

    encode(&steps, deny, socket)
}

fn encode(steps: &[(u16, To, To, u32)], deny: usize, socket: usize) -> Vec<u8> {
    let target = |at: usize, to: To| match to {
        To::Next => 0,
        To::Deny => jump(at, deny),
        To::Socket => jump(at, socket),
    };

    steps
        .iter()
        .enumerate()
        .flat_map(|(at, (code, yes, no, value))| {
            let mut step = code.to_le_bytes().to_vec();

            step.extend([target(at, *yes), target(at, *no)]);
            step.extend(value.to_le_bytes());
            step
        })
        .collect()
}

/// The offset of a jump from step AT to step TO (BPF jumps count from the next step).
fn jump(at: usize, to: usize) -> u8 {
    u8::try_from(to - at - 1).expect("a short filter")
}

/// The filter into `FD` of COMMAND's child, before it runs bwrap (a memfd: 0 file on disk).
pub(super) fn attach(command: &mut Command) {
    let program = program();

    // SAFETY: the closure runs in the child between fork and exec: only async-signal-safe
    // calls (memfd_create, write, lseek, dup2, close) on a buffer made before the fork.
    unsafe {
        command.pre_exec(move || {
            let fd = libc::memfd_create(c"codehead-seccomp".as_ptr(), 0);

            if fd < 0 || libc::write(fd, program.as_ptr().cast(), program.len()) < 0 {
                return Err(std::io::Error::last_os_error());
            }

            libc::lseek(fd, 0, libc::SEEK_SET);

            if fd != FD {
                libc::dup2(fd, FD);
                libc::close(fd);
            }

            Ok(())
        });
    }
}

/// The filter for a COMMAND with `--seccomp FD` started by `posix_spawn` (0 `pre_exec` runs
/// there): a memfd made here, FD in the child. Other commands: 0 fd.
pub(super) fn inherited(command: &Command) -> std::io::Result<Vec<(OwnedFd, i32)>> {
    use std::io::{Seek, Write};

    let number = FD.to_string();
    let args: Vec<&std::ffi::OsStr> = command.get_args().collect();
    let filtered = args
        .windows(2)
        .any(|window| matches!(window, [flag, value] if *flag == "--seccomp" && *value == number.as_str()));

    if !filtered {
        return Ok(Vec::new());
    }

    // SAFETY: memfd_create(2) with a static name; the fd is owned at once.
    let fd = unsafe { libc::memfd_create(c"codehead-seccomp".as_ptr(), libc::MFD_CLOEXEC) };

    if fd < 0 {
        return Err(std::io::Error::last_os_error());
    }

    // SAFETY: FD is a new open fd of this process, owned by 0 other value.
    let mut file = std::fs::File::from(unsafe { OwnedFd::from_raw_fd(fd) });

    file.write_all(program())?;
    file.seek(std::io::SeekFrom::Start(0))?;

    Ok(vec![(file.into(), FD)])
}

#[cfg(test)]
#[path = "seccomp_tests.rs"]
mod tests;
