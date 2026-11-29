use super::*;

#[test]
fn compilers_count_as_builds_other_processes_do_not() {
    let names = "systemd\n/usr/bin/rustc\nrustc\nzsh\ncc1plus\nnvim\n";

    let found = builders(names);

    assert_eq!(found, ["cc1plus", "rustc"]);
    assert_eq!(builders("bash\ncargo-watch\n").len(), 0);
}

#[test]
fn the_fingerprint_is_stable_and_names_cpu_kernel_governor() {
    let first = fingerprint();

    assert_eq!(first, fingerprint());
    assert_eq!(first.len(), 16);
    assert_eq!(describe().matches(" · ").count(), 2);
}
