use super::*;
use crate::domain::landed::PrSeen;

fn seen(label: &str, state: gh::State) -> PrSeen {
    PrSeen {
        label: label.into(),
        state,
        head: "feature".into(),
        head_oid: "abc".into(),
    }
}

#[test]
fn a_merged_pr_is_never_read_again_a_closed_one_rarely() {
    let last = [seen("b#1", gh::State::Merged), seen("b#2", gh::State::Closed)];
    let pr = |number: u64| gh::PrRef::new("a/b", number);

    let reads = |pass: u64| [1, 2, 3].map(|number| due(&last, &pr(number), pass));

    assert_eq!(reads(0), [false, true, true]);
    assert_eq!(reads(3), [false, false, true]);
    assert_eq!(reads(CLOSED_EVERY), [false, true, true]);
}
