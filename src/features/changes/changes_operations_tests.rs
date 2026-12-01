use super::*;
use crate::domain::changes::Pr;

#[test]
fn the_branch_pr_is_read_often_only_while_its_checks_run() {
    let pr = |state: &str, pending: usize| Pr {
        state: state.into(),
        pending,
        ..Pr::default()
    };

    let every = |read: Option<&Pr>| pr_every(read).as_secs();

    assert_eq!(every(Some(&pr("OPEN", 2))), 30);
    assert_eq!(every(Some(&pr("OPEN", 0))), 120);
    assert_eq!(every(None), 120);
    assert_eq!(every(Some(&pr("MERGED", 0))), 600);
    assert_eq!(every(Some(&pr("CLOSED", 1))), 600);
}
