use super::*;

/// A thread without a repo works in $HOME, wherever codehead was opened.
#[test]
fn an_in_place_start_works_in_home() {
    let home = Path::new("/home/ada");

    let plan = plan(home, home, &Target::InPlace);

    assert_eq!(plan.dir, home);
    assert_eq!(plan.label, "ada");
    assert!(plan.worktree.is_none());
}
