#[test]
fn frontmatter_split() {
    let style = super::parse("x", "---\nname: MECHA\ndescription: d\n---\n\nbody line\n");

    assert_eq!(style.name, "MECHA");
    assert_eq!(style.body, "body line");
}

#[test]
fn a_body_that_starts_with_a_list_keeps_its_first_dash() {
    let style = super::parse("x", "---\nname: MECHA\n---\n- short\n- plain\n");

    assert_eq!(style.body, "- short\n- plain");
}
