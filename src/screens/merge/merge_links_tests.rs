use std::cell::Cell;

use super::*;

#[test]
fn a_link_to_a_pr_that_is_not_on_github_gets_0_tab() {
    let asked = Cell::new(0);
    let links = [
        PrRef::new("links-test/app", 6),
        PrRef::new("owner/name", 123),
        PrRef::new("links-test/offline", 2),
    ];

    let exists = |pr: &PrRef| {
        asked.set(asked.get() + 1);

        match pr.repo.as_str() {
            "links-test/app" => Ok(true),
            "owner/name" => Ok(false),
            _ => Err("0 network".to_string()),
        }
    };

    let kept = real(&links, &exists);

    // the example of a doc is out; 0 answer: the link stays
    assert_eq!(kept, [links[0].clone(), links[2].clone()]);
    assert_eq!(asked.get(), 3);

    // the next read: only the PR with 0 answer is asked again
    let kept = real(&links, &exists);

    assert_eq!(kept.len(), 2);
    assert_eq!(asked.get(), 4);
}
