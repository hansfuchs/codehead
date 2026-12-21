use super::page;

#[test]
fn a_page_tells_its_version_and_who_reads_it() {
    let found = page(
        r#"{"read":"owner","seq":11,"slug":"57e8","title":"Plan","url":"https://claude.ai/artifact/B"} then words"#,
    )
    .unwrap();

    assert_eq!(
        (found.slug.as_str(), found.title.as_str(), found.version, found.readers),
        ("57e8", "Plan", 11, "only you")
    );
}

#[test]
fn an_answer_without_a_page_is_none() {
    assert_eq!(page("conflict: the version is not live"), None);
    assert_eq!(page(r#"{"error":"no"}"#), None);
}
