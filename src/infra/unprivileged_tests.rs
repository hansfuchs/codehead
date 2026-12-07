use super::*;

use crate::infra::fixture::temp_dir;

/// A tool without the setuid bit: 0 copy, the system one stays.
#[test]
fn plain_tool_not_copied() {
    let dir = temp_dir("unprivileged-plain");
    let source = dir.join("tool");

    std::fs::write(&source, "#!/bin/sh\n").expect("tool written");

    let copied = copy_one(&source, &dir.join("copy"), &[]);

    assert_eq!(copied, None);
    assert!(!dir.join("copy").exists());
}

/// macOS `/bin/ps` (setuid root): the copy has 0 setuid bit and lists this process.
#[test]
fn ps_copy_runs_without_setuid() {
    use std::os::unix::fs::PermissionsExt;

    let system = Path::new("/bin/ps");
    let setuid = std::fs::metadata(system).is_ok_and(|meta| meta.permissions().mode() & 0o4000 != 0);

    if !setuid {
        eprintln!("skipped: 0 setuid /bin/ps here");
        return;
    }

    let dir = temp_dir("unprivileged-ps");

    let probe = ["-o", "pid=", "-p", "1"];

    let Some(copy) = copy_one(system, &dir.join("ps"), &probe) else {
        eprintln!("skipped: this macOS refuses to run the ps copy");

        assert!(!dir.join("ps").exists());

        return;
    };

    let output = std::process::Command::new(&copy)
        .args(["-o", "pid=", "-p", &std::process::id().to_string()])
        .output()
        .expect("ps runs");

    let mode = std::fs::metadata(&copy).expect("copy").permissions().mode();

    assert_eq!(mode & 0o4000, 0);
    assert_eq!(
        String::from_utf8_lossy(&output.stdout).trim(),
        std::process::id().to_string()
    );
}
