use super::tty_gone;
use std::fs::{File, OpenOptions};
use std::os::fd::AsRawFd;
use std::os::unix::fs::OpenOptionsExt;

/// A closed pty counts as gone, so no crossterm read spins on it.
#[test]
fn tty_gone_on_hang_up_and_on_no_tty() {
    if crate::infra::sandbox::skip_nested("a pty") {
        return;
    }

    let (master, slave_file) = pseudo_terminal();
    let slave = slave_file.as_raw_fd();

    assert_eq!(tty_gone(slave), None, "live pty");

    drop(master);

    // a child another test starts right now holds the master until its exec
    let end = std::time::Instant::now() + std::time::Duration::from_secs(2);

    while tty_gone(slave).is_none() && std::time::Instant::now() < end {
        std::thread::sleep(std::time::Duration::from_millis(5));
    }

    assert_eq!(tty_gone(slave).as_deref(), Some("terminal closed"));

    let mut fds = [0; 2];

    // SAFETY: FDS has room for the 2 fds pipe writes.
    assert_eq!(unsafe { libc::pipe(fds.as_mut_ptr()) }, 0);
    assert_eq!(tty_gone(fds[0]).as_deref(), Some("no terminal"));
    assert_eq!(tty_gone(-1).as_deref(), Some("no terminal"));

    // SAFETY: each fd is open.
    unsafe {
        libc::close(fds[0]);
        libc::close(fds[1]);
    }
}

/// ptsname answers in 1 buffer of the whole process: 2 tests at once read each other's name.
static NAME: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn pseudo_terminal() -> (File, File) {
    let master = OpenOptions::new()
        .read(true)
        .write(true)
        .custom_flags(libc::O_NOCTTY)
        .open("/dev/ptmx")
        .unwrap();

    let _held = NAME.lock();

    let name = unsafe {
        assert_eq!(libc::grantpt(master.as_raw_fd()), 0);
        assert_eq!(libc::unlockpt(master.as_raw_fd()), 0);
        assert_ne!(libc::fcntl(master.as_raw_fd(), libc::F_GETFD) & libc::FD_CLOEXEC, 0);
        let name = libc::ptsname(master.as_raw_fd());

        assert!(!name.is_null());
        std::ffi::CStr::from_ptr(name).to_string_lossy().into_owned()
    };

    let slave = OpenOptions::new()
        .read(true)
        .write(true)
        .custom_flags(libc::O_NOCTTY)
        .open(name)
        .unwrap();

    (master, slave)
}

fn input_flags(fd: i32) -> libc::tcflag_t {
    super::line_settings(fd).unwrap().c_iflag
}

/// A CLI that ends in raw mode gets the line settings back only when run in the foreground.
#[test]
fn a_foreground_command_gets_the_line_settings_back() {
    if crate::infra::sandbox::skip_nested("a pty") {
        return;
    }

    let (_master, slave_file) = pseudo_terminal();
    let slave = slave_file.as_raw_fd();

    let raw = || {
        let mut command = std::process::Command::new("stty");

        command.args(["raw", "-icrnl"]).stdin(slave_file.try_clone().unwrap());
        command
    };

    assert_ne!(input_flags(slave) & libc::ICRNL, 0, "a new pty translates enter");

    let status = super::run_foreground(&mut raw(), slave).unwrap();

    assert!(status.success());
    assert_ne!(input_flags(slave) & libc::ICRNL, 0, "back after the command");

    raw().status().unwrap();

    assert_eq!(input_flags(slave) & libc::ICRNL, 0, "a plain run stays raw");
}

/// ctrl+c in a full-screen child goes to the whole foreground group: codehead stays.
#[test]
fn ctrl_c_in_a_child_leaves_codehead_running() {
    let survived = super::sparing_ctrl_c(|| {
        // SAFETY: a signal to this thread; the handler above does nothing.
        unsafe { libc::raise(libc::SIGINT) }
    });

    assert_eq!(survived, 0);
}
