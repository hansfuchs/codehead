use super::*;

#[test]
fn a_long_confirm_question_wraps_in_the_modal() {
    let mut view = view(parse(super::tests_support::DIFF));

    view.modal_state.modal = Some(Modal::Confirm {
        question: "ship gate: bench runs: binary_size. Ship anyway? The override goes into the PR body.".into(),
        yes: false,
        then: Then::ClearStash,
    });

    let all = screen(&mut view, 80, 30).join("\n");

    assert!(all.contains("Ship anyway?"), "{all}");
    assert!(all.contains("PR body."), "{all}");
    assert!(!all.contains('…'), "{all}");
}

#[test]
fn a_long_comment_wraps_under_its_head() {
    let mut view = view(parse(super::tests_support::DIFF));
    let long = "word ".repeat(40);

    view.comment_state.comments.clear();
    view.comment_state.comments.push(Comment {
        path: "src/a.rs".into(),
        line: 11,
        text: format!("{long}end"),
        id: "c1".into(),
        ..Default::default()
    });
    view.layout.built = None;
    view.build(60);

    let rows: Vec<String> = (0..view.layout.rows.len())
        .filter(|&i| view.layout.rows[i].comment == Some(0))
        .map(|i| text_of(&view, i))
        .collect();

    assert!(rows.len() > 2, "{rows:?}");
    assert!(rows.last().unwrap().contains("end"), "{rows:?}");
    assert!(rows.iter().all(|row| !row.contains('…')), "{rows:?}");
}
