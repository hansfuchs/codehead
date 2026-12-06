use super::*;

const MOUNTINFO: &str = "\
936 755 0:164 / /home/me/.cache rw,relatime - overlay overlay rw,lowerdir=/proc/self/fd/8,upperdir=/tmp-overlay-upper-0,workdir=/tmp-overlay-work-0,userxattr
940 755 0:170 / /home/me/my\\040state rw - overlay overlay rw,lowerdir=/lower,upperdir=/var/upper,workdir=/var/work
946 936 0:173 / /home/me/.cache/huggingface rw - tmpfs tmpfs rw,mode=755
";

#[test]
fn mounts_name_their_point_and_whether_bwrap_made_an_overlay() {
    let found = mounts(MOUNTINFO);

    assert_eq!(
        found,
        vec![
            (PathBuf::from("/home/me/.cache"), Some(true)),
            (PathBuf::from("/home/me/my state"), Some(false)),
            (PathBuf::from("/home/me/.cache/huggingface"), None),
        ]
    );
}

/// A path below an overlay point is on the overlay; a tmpfs below it is not.
#[test]
fn a_path_below_an_overlay_point_is_on_the_overlay() {
    let found = mounts(MOUNTINFO);

    let below = overlay_at(&found, Path::new("/home/me/.cache/cargo"));
    let on_tmpfs = overlay_at(&found, Path::new("/home/me/.cache/huggingface/hub"));
    let outside = overlay_at(&found, Path::new("/home/me/.m2"));

    assert_eq!(below, Some(true));
    assert_eq!(on_tmpfs, None);
    assert_eq!(outside, None);
}

/// 2 mounts on 1 point: the last one counts (the kernel shows it).
#[test]
fn the_last_mount_on_a_point_wins() {
    let stacked = "\
1 0 0:1 / /home/me/.cache rw - overlay overlay rw,upperdir=/tmp-overlay-upper-0
2 1 0:2 / /home/me/.cache rw - tmpfs tmpfs rw
";
    let found = mounts(stacked);

    let at = overlay_at(&found, Path::new("/home/me/.cache"));

    assert_eq!(at, None);
}

/// bwrap 0.10 on takes overlays; Ubuntu 24.04's 0.9 does not.
#[test]
fn overlays_need_a_newer_bwrap_than_ubuntu_24_ships() {
    assert!(takes_overlays("bubblewrap 0.13.1\n"));
    assert!(takes_overlays("bubblewrap 0.10.0"));
    assert!(!takes_overlays("bubblewrap 0.9.0"));
    assert!(!takes_overlays(""));
}

#[test]
fn overlays_need_overlay_in_the_kernel_filesystems() {
    assert!(lists_overlay("nodev\tsysfs\nnodev\toverlay\n\tbtrfs\n"));
    assert!(!lists_overlay("nodev\tsysfs\n\tbtrfs\n"));
    assert!(!lists_overlay(""));
}

/// A bwrap without overlays: a layer becomes a plain write, never an option it refuses.
#[test]
fn a_layer_without_overlays_is_a_plain_write() {
    let home = crate::infra::fixture::temp_dir("bwrap-plain-layer");
    let policy = Policy {
        layered: vec![home.clone()],
        ..Policy::default()
    };

    let args: Vec<String> = args_on(&policy, &[], false)
        .into_iter()
        .map(|arg| arg.to_string_lossy().into_owned())
        .collect();
    let shown = home.to_string_lossy();

    assert!(!args.iter().any(|arg| arg.contains("overlay")), "{args:?}");
    assert!(
        args.windows(3).any(|window| window == ["--bind", &shown, &shown]),
        "{args:?}"
    );

    let _ = std::fs::remove_dir_all(&home);
}

/// In a sandbox already: an outer layer takes the writes, a host overlay stays read only, the
/// rest gets a layer of its own.
#[test]
fn a_layer_on_an_overlay_binds_instead_of_a_nested_overlay() {
    let home = crate::infra::fixture::temp_dir("bwrap-layers");
    let [cache, state, maven] = [".cache", "my state", ".m2"].map(|name| home.join(name));

    for dir in [&cache, &state, &maven] {
        std::fs::create_dir_all(dir).unwrap();
    }

    let mounted = vec![(cache.clone(), Some(true)), (state.clone(), Some(false))];
    let policy = Policy {
        layered: vec![cache.clone(), state.clone(), maven.clone()],
        ..Policy::default()
    };

    let args: Vec<String> = args_on(&policy, &mounted, true)
        .into_iter()
        .map(|arg| arg.to_string_lossy().into_owned())
        .collect();

    let at = |flag: &str, path: &PathBuf| {
        let path = path.to_string_lossy();

        args.windows(3).any(|window| window == [flag, &path, &path])
    };

    assert!(at("--bind", &cache), "{args:?}");
    assert!(at("--ro-bind", &state), "{args:?}");
    assert!(
        args.windows(2)
            .any(|window| window[0] == "--overlay-src" && window[1] == maven.to_string_lossy()),
        "{args:?}"
    );

    let _ = std::fs::remove_dir_all(&home);
}

/// The mount of PATH by a plain scan: the longest point above it (0 `/`), the last one of
/// equal points.
fn scanned(mounts: &[Mount], path: &Path) -> Option<bool> {
    let mut best: Option<&Mount> = None;

    for mount in mounts
        .iter()
        .filter(|(point, _)| point != Path::new("/") && path.starts_with(point))
    {
        if best.is_none_or(|kept| mount.0.as_os_str().len() >= kept.0.as_os_str().len()) {
            best = Some(mount);
        }
    }

    best.and_then(|(_, overlay)| *overlay)
}

/// 2000 generated mount tables: `overlay_at` answers as the plain scan for every path.
#[test]
fn generated_mount_tables_answer_as_a_plain_scan() {
    const POINTS: [&str; 6] = ["/", "/home", "/home/me", "/home/me/.cache", "/home/mex", "/tmp"];
    const PATHS: [&str; 4] = ["/home/me/.cache/x", "/home/me", "/home/mex/y", "/var"];
    const KINDS: [Option<bool>; 3] = [None, Some(false), Some(true)];

    let mut random = crate::infra::fixture::Random::default();

    for _ in 0..2000 {
        let count = random.below(6);

        let table: Vec<Mount> = (0..count)
            .map(|_| {
                let point = random.pick(&POINTS);
                let kind = KINDS[random.below(3)];

                (PathBuf::from(point), kind)
            })
            .collect();

        for path in PATHS.map(Path::new) {
            assert_eq!(overlay_at(&table, path), scanned(&table, path), "{table:?} {path:?}");
        }
    }
}
