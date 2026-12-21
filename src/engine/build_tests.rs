use super::*;

/// A fake binary in its own temp dir, and its build in that dir's `bin`.
fn fake(name: &str) -> (PathBuf, PathBuf, Build) {
    let base = std::env::temp_dir().join(format!("codehead-build-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let bin = base.join("codehead");

    std::fs::create_dir_all(&base).unwrap();
    std::fs::write(&bin, "binary").unwrap();
    let id = id_of(&bin).unwrap();
    let build = Build {
        dir: base.join("bin").join(&id),
        id,
    };

    (base, bin, build)
}

#[test]
fn a_build_dir_holds_the_binary_and_its_shims_and_is_written_once() {
    use std::os::unix::fs::PermissionsExt;

    let (base, bin, build) = fake("stage");

    stage(&bin, &build).unwrap();
    std::fs::write(&bin, "rebuilt").unwrap();
    stage(&bin, &build).unwrap();

    let mode = std::fs::metadata(build.exe()).unwrap().permissions().mode();

    assert_eq!(std::fs::read_to_string(build.exe()).unwrap(), "binary");
    assert_eq!(mode & 0o777, 0o755);
    assert_eq!(
        std::fs::read_link(build.dir.join("git")).unwrap(),
        PathBuf::from("codehead")
    );
    assert_eq!(
        std::fs::read_link(build.dir.join("gh")).unwrap(),
        PathBuf::from("codehead")
    );

    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn a_new_file_is_a_new_build() {
    let (base, bin, build) = fake("id");

    std::fs::remove_file(&bin).unwrap();
    std::fs::write(&bin, "rebuilt binary").unwrap();

    assert_ne!(id_of(&bin), Some(build.id));
    assert_eq!(id_of(&base.join("missing")), None);

    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn a_sweep_keeps_the_builds_in_use_and_drops_old_copies() {
    let (base, bin, build) = fake("sweep");
    let root = base.join("bin");
    let old = root.join("1-2-3");
    let legacy = root.join("codehead-30706456-1795795612");

    let young = root.join("4-5-6");
    let hour_ago = std::time::SystemTime::now() - std::time::Duration::from_hours(1);

    stage(&bin, &build).unwrap();
    std::fs::create_dir_all(&old).unwrap();
    std::fs::create_dir_all(&young).unwrap();
    std::fs::write(&legacy, "old").unwrap();

    for path in [&old, &legacy] {
        std::fs::File::open(path).unwrap().set_modified(hour_ago).unwrap();
    }

    sweep_in(&root, std::slice::from_ref(&build.id));

    assert!(build.exe().is_file());
    assert!(!old.exists());
    assert!(!legacy.exists());

    // a host that just started (its marker not written yet): its build stays
    assert!(young.exists());

    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn the_running_test_binary_is_never_outdated_against_itself() {
    let id = id_of(&exe()).unwrap();

    assert!(!outdated(&id));
    assert!(outdated("0-0-0"));
}

#[test]
fn a_program_that_is_not_installed_has_no_stand_in() {
    let shims = installed(&["sh", "codehead-0-such-program"]);

    assert_eq!(shims, ["sh"]);
}
