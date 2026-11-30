use super::*;

#[test]
fn wanted_caps_hard_limit_at_kernel_maximum() {
    assert_eq!(wanted(libc::RLIM_INFINITY, Some(245_760)), 245_760);
    assert_eq!(wanted(4096, Some(245_760)), 4096);
    assert_eq!(wanted(524_288, None), 524_288);
}

#[test]
fn raise_limit_lifts_a_low_soft_limit() {
    let before = current().unwrap();
    let mut low = before;

    low.rlim_cur = 256.min(before.rlim_max);

    // SAFETY: LOW is a live rlimit; a lower soft limit is always allowed.
    assert_eq!(unsafe { libc::setrlimit(libc::RLIMIT_NOFILE, &raw const low) }, 0);

    raise_limit();
    let after = current().unwrap();

    assert!(
        after.rlim_cur >= before.rlim_cur.min(OPEN_MAX),
        "{} < {}",
        after.rlim_cur,
        before.rlim_cur
    );
    assert!(after.rlim_cur > low.rlim_cur || low.rlim_cur == before.rlim_max);
}
