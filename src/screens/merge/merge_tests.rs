use super::test_support::*;
pub(crate) use super::test_support::{pr, with};
use super::*;

#[test]
fn the_keys_walk_the_stops_not_the_lines() {
    let mut merge = with(pr());

    // the 1st key: from the title to the labels row, its 1st stop; → along it
    key(&mut merge, KeyCode::Down);

    assert_eq!(focus(&merge), Some(Stop::Label(0)));

    key(&mut merge, KeyCode::Right);

    assert_eq!(focus(&merge), Some(Stop::AddLabel));

    // ↓ leaves the row: the actions box, status + update + merge share its row
    key(&mut merge, KeyCode::Down);

    assert_eq!(focus(&merge), Some(Stop::Status));

    key(&mut merge, KeyCode::Right);

    assert_eq!(focus(&merge), Some(Stop::Update));

    key(&mut merge, KeyCode::Right);

    assert_eq!(focus(&merge), Some(Stop::Merge));

    key(&mut merge, KeyCode::Down);

    assert_eq!(focus(&merge), Some(Stop::Checks));

    // → shows the checks: failed + passed (skipped: 1 gray line), ← hides them
    key(&mut merge, KeyCode::Right);
    key(&mut merge, KeyCode::Down);

    assert_eq!(focus(&merge), Some(Stop::Check(0)));

    key(&mut merge, KeyCode::Down);

    assert_eq!(focus(&merge), Some(Stop::Check(1)));

    // the views row, then the view's stops
    key(&mut merge, KeyCode::Down);

    assert_eq!(focus(&merge), Some(Stop::Subs));

    key(&mut merge, KeyCode::Down);

    assert_eq!(focus(&merge), Some(Stop::NewComment));

    key(&mut merge, KeyCode::Up);
    key(&mut merge, KeyCode::Up);
    key(&mut merge, KeyCode::Left);

    assert_eq!(focus(&merge), Some(Stop::Checks));
    assert!(!merge.tab_ref().unwrap().checks_open);

    // up into a row: its 1st stop
    key(&mut merge, KeyCode::Up);

    assert_eq!(focus(&merge), Some(Stop::Status));
}

#[test]
fn enter_on_comments_edits_own_replies_to_line_threads_quotes_others() {
    let mut merge = with(pr());

    merge.tab().unwrap().focus = Some(Stop::Comment(0, 0));
    key(&mut merge, KeyCode::Enter);

    // someone's flat comment: a new comment that quotes it
    let tab = merge.tab_ref().unwrap();

    assert!(
        matches!(tab.input.edit, Some((Edit::Comment, ref textarea)) if textarea.text().starts_with("@rev wrote:\n> looks off"))
    );

    key(&mut merge, KeyCode::Esc);

    // a line thread: a real reply
    merge.tab().unwrap().focus = Some(Stop::Comment(1, 0));
    key(&mut merge, KeyCode::Enter);

    assert!(matches!(
        merge.tab_ref().unwrap().input.edit,
        Some((Edit::Reply(1, 2), _))
    ));

    key(&mut merge, KeyCode::Esc);

    // own reply: edit / delete
    merge.tab().unwrap().focus = Some(Stop::Comment(1, 1));
    key(&mut merge, KeyCode::Enter);

    assert!(matches!(
        merge.tab_ref().unwrap().input.menu,
        Some(Menu::Mine {
            thread: 1,
            comment: 1,
            ..
        })
    ));

    key(&mut merge, KeyCode::Enter);

    assert!(
        matches!(merge.tab_ref().unwrap().input.edit, Some((Edit::Change(1, 1, Kind::Line, 3), ref textarea)) if textarea.text() == "because")
    );
}

#[test]
fn merge_asks_twice_update_prompts_the_agent() {
    let mut merge = with(pr());

    merge.tab().unwrap().focus = Some(Stop::Merge);
    let act = key(&mut merge, KeyCode::Enter);

    assert!(
        matches!(act, Act::Toast(ref toast) if toast.contains("enter again: merge when ready (squash)")),
        "{act:?}"
    );

    // update: a 1st enter asks, a 2nd sends the prompt
    merge.tab().unwrap().focus = Some(Stop::Update);
    let act = key(&mut merge, KeyCode::Enter);

    assert!(
        matches!(act, Act::Toast(ref toast) if toast.contains("enter again: the agents update")),
        "{act:?}"
    );

    let act = key(&mut merge, KeyCode::Enter);

    assert!(
        matches!(act, Act::Prompt(ref prompt) if prompt.contains("Update the branch `feat/x`") && prompt.contains("0 conflicts expected")),
        "{act:?}"
    );

    let mut pr = pr();

    pr.mergeable = "CONFLICTING".into();
    let mut conflicted = with(pr);

    conflicted.tab().unwrap().focus = Some(Stop::Update);
    key(&mut conflicted, KeyCode::Enter);
    let act = key(&mut conflicted, KeyCode::Enter);

    assert!(
        matches!(act, Act::Prompt(ref prompt) if prompt.contains("resolve every conflict")),
        "{act:?}"
    );
}

#[test]
fn a_label_goes_on_double_d_and_brackets_type_into_the_diff_filter() {
    let mut pr = pr();

    pr.labels = vec![gh::Label {
        name: "bug".into(),
        color: String::new(),
    }];
    let mut merge = with(pr);

    merge.tab().unwrap().focus = Some(Stop::Label(0));
    let act = key(&mut merge, KeyCode::Enter);

    assert!(
        matches!(act, Act::Toast(ref toast) if toast.contains("d d: remove the label")),
        "enter: the hint only, {act:?}"
    );

    let act = key(&mut merge, KeyCode::Char('d'));

    assert!(
        matches!(act, Act::Toast(ref toast) if toast.contains("d again: remove the label bug")),
        "{act:?}"
    );

    // another stop between: the arm goes
    merge.tab().unwrap().focus = Some(Stop::Update);
    key(&mut merge, KeyCode::Enter);
    merge.tab().unwrap().focus = Some(Stop::Label(0));
    let act = key(&mut merge, KeyCode::Char('d'));

    assert!(
        matches!(act, Act::Toast(ref toast) if toast.contains("d again: remove the label")),
        "{act:?}"
    );

    // the PR diff's filter takes [ ] < > as text, 0 PR switch
    key(&mut merge, KeyCode::Char('>'));
    key(&mut merge, KeyCode::Char('>'));
    merge.tab().unwrap().focus = None;
    merge.key(KeyEvent::new(KeyCode::Char('f'), KeyModifiers::CONTROL));

    for character in "[a]<>".chars() {
        key(&mut merge, KeyCode::Char(character));
    }

    assert_eq!(merge.tab_ref().unwrap().sub, Sub::Changes);
    assert!(merge.typing(), "the filter still takes keys");
}

#[test]
fn the_changes_view_reaches_the_bar_rows() {
    let mut merge = with(pr());
    let sub = |merge: &Merge| merge.tab_ref().unwrap().sub;

    // > steps the views: comments → description → changes, the views row has the keys
    key(&mut merge, KeyCode::Char('>'));

    assert_eq!((sub(&merge), focus(&merge)), (Sub::Description, Some(Stop::Subs)));

    key(&mut merge, KeyCode::Char('>'));

    assert_eq!((sub(&merge), focus(&merge)), (Sub::Changes, Some(Stop::Subs)));

    // ↓: into the diff; ↑ on its 1st row: the views row; ←→ there: the view, the focus stays
    key(&mut merge, KeyCode::Down);

    assert_eq!(focus(&merge), None);

    key(&mut merge, KeyCode::Up);

    assert_eq!(focus(&merge), Some(Stop::Subs));

    key(&mut merge, KeyCode::Left);

    assert_eq!((sub(&merge), focus(&merge)), (Sub::Description, Some(Stop::Subs)));

    key(&mut merge, KeyCode::Right);

    assert_eq!((sub(&merge), focus(&merge)), (Sub::Changes, Some(Stop::Subs)));
    assert!(merge.hints().contains("←→: view"), "{}", merge.hints());

    // ↑: 0 row over the views row, it keeps the keys; ↓: back in the diff
    key(&mut merge, KeyCode::Up);

    assert_eq!(focus(&merge), Some(Stop::Subs));

    key(&mut merge, KeyCode::Down);

    assert_eq!((sub(&merge), focus(&merge)), (Sub::Changes, None));

    // enter on the views row: into the diff too
    key(&mut merge, KeyCode::Up);
    key(&mut merge, KeyCode::Enter);

    assert_eq!(focus(&merge), None);
}

#[test]
fn the_title_edits_in_place() {
    let mut merge = with(pr());

    merge.tab().unwrap().focus = Some(Stop::Title);
    key(&mut merge, KeyCode::Enter);

    assert!(merge.typing());

    for character in " now".chars() {
        key(&mut merge, KeyCode::Char(character));
    }

    key(&mut merge, KeyCode::Enter);

    // saved: on screen at once (the gh call fails in tests: a note)
    assert_eq!(merge.tab_ref().unwrap().pr.as_ref().unwrap().title, "Add X now");
    assert!(!merge.typing());
}

#[test]
fn the_overview_draws() {
    let mut merge = with(pr());

    merge.tab().unwrap().checks_open = true;
    let text = draw(&mut merge, 100, 60);

    for want in [
        "acme/platform · me · opened",
        "Add X #12",
        "open ▾",
        "main ← feat/x",
        " bug × ",
        "+ label",
        "checks failed",
        "update branch",
        "merge when ready · squash",
        "1 failed",
        "1 passed",
        "1 skipped",
        "CI / lint",
        "required",
        " comments 2   description   changes ",
        "+ write a comment",
        "rev ·",
        "↳ me (you)",
        "because",
    ] {
        assert!(text.contains(want), "{want} missing:\n{text}");
    }

    // the description: a view of its own, 0 rows of it under the comments
    assert!(!text.contains("the body"), "{text}");

    // the skipped check: only counted
    assert!(!text.contains("CD / deploy"));
}

#[test]
fn a_label_click_removes_the_plus_opens_the_dropdown() {
    let mut merge = with(pr());

    draw(&mut merge, 100, 60);
    let plus = merge
        .layout
        .hits
        .iter()
        .find(|(_, stop)| *stop == Stop::AddLabel)
        .map(|(rect, _)| *rect)
        .unwrap();

    merge.mouse(MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column: plus.x,
        row: plus.y,
        modifiers: KeyModifiers::NONE,
    });

    assert!(matches!(merge.tab_ref().unwrap().input.menu, Some(Menu::Labels { .. })));

    // the dropdown filters as it is typed
    merge.labels.insert(
        "acme/platform".into(),
        vec![
            gh::Label {
                name: "ui".into(),
                color: "00ff00".into(),
            },
            gh::Label {
                name: "backend".into(),
                color: "0000ff".into(),
            },
            gh::Label {
                name: "bug".into(),
                color: String::new(),
            },
        ],
    );

    assert_eq!(merge.label_opts("").len(), 2, "the PR's own label: not offered");

    key(&mut merge, KeyCode::Char('b'));

    assert_eq!(
        merge.label_opts("b").first().map(|label| label.name.as_str()),
        Some("backend")
    );
}

fn click_text(merge: &mut Merge, text: &str) {
    let screen = draw(merge, 100, 60);
    let (row, line) = screen
        .lines()
        .enumerate()
        .find(|(_, line)| line.contains(text))
        .expect("the text is on screen");
    let column = line[..line.find(text).unwrap()].chars().count() as u16;

    merge.mouse(MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column: column + 1,
        row: row as u16,
        modifiers: KeyModifiers::NONE,
    });
}

#[test]
fn the_views_row_picks_comments_description_changes() {
    let mut merge = with(pr());
    let text = draw(&mut merge, 100, 60);
    let rows: Vec<&str> = text.lines().collect();

    // row 1: 0 tabs (the views have their row under the checks)
    assert!(!rows[1].contains("changes"), "{}", rows[1]);
    assert_eq!(merge.tab_ref().unwrap().sub, Sub::Comments);

    // a click on a view picks it; the views row keeps the keys
    click_text(&mut merge, " description ");
    let text = draw(&mut merge, 100, 60);

    assert_eq!(merge.tab_ref().unwrap().sub, Sub::Description);
    assert!(text.contains("the body"), "{text}");
    assert!(!text.contains("+ write a comment"), "{text}");
    assert_eq!(focus(&merge), Some(Stop::Subs));

    // enter: into the view (the description: its edit); ↓ from the views row too
    key(&mut merge, KeyCode::Enter);

    assert_eq!(focus(&merge), Some(Stop::Body));

    // the changes: the views row stays in view, over the diff
    click_text(&mut merge, " changes ");
    let text = draw(&mut merge, 100, 60);

    assert_eq!(merge.tab_ref().unwrap().sub, Sub::Changes);
    assert!(
        text.lines()
            .nth(2)
            .unwrap()
            .contains(" comments 2   description   changes "),
        "{text}"
    );

    click_text(&mut merge, " comments 2 ");

    assert_eq!(merge.tab_ref().unwrap().sub, Sub::Comments);
}

#[test]
fn a_comment_is_a_panel_of_1_width_on_the_bg_of_a_file() {
    let mut merge = with(pr());
    let buf = buffer(&mut merge, 120, 60);
    let panel = crate::ui::theme::pal().surface0;

    let row_of = |text: &str| {
        (0..60u16)
            .find(|&y| {
                (0..120u16)
                    .map(|x| buf[(x, y)].symbol().to_string())
                    .collect::<String>()
                    .contains(text)
            })
            .expect("the text is on screen")
    };

    // the head, the file and line, the text, a reply: every row of a panel ends in the same
    // column (text: max. 80)
    for text in ["rev · ?", "src/x.rs:4", "why?", "↳ me (you)", "because"] {
        let y = row_of(text);
        let cells: Vec<bool> = (0..120u16).map(|x| buf[(x, y)].bg == panel).collect();

        assert_eq!(cells.iter().filter(|on| **on).count(), 84, "{text}");
        assert!(cells[1] && cells[84] && !cells[85], "{text}");
    }

    // 0 box lines
    let text = draw(&mut merge, 120, 60);
    let comments = text.split(" comments 2 ").nth(1).unwrap();

    assert!(
        !comments.contains('╭') && !comments.contains('╰') && !comments.contains('│'),
        "{comments}"
    );
}

/// PARAGRAPHS numbered paragraphs, 1 row each: `row 0`, a blank row, `row 1`, …
fn tall(paragraphs: usize) -> String {
    (0..paragraphs)
        .map(|i| format!("row {i}"))
        .collect::<Vec<_>>()
        .join("\n\n")
}

#[test]
fn the_arrows_scroll_through_a_comment_taller_than_the_view() {
    let mut fixture = pr();

    fixture.threads[0].root.body = tall(30);
    let mut merge = with(fixture);

    merge.tab().unwrap().focus = Some(Stop::Comment(0, 0));
    let text = draw(&mut merge, 100, 20);

    // the comment starts in view, its end is under the view
    assert!(text.contains("row 0") && !text.contains("row 29"), "{text}");

    // ↓: the view moves, the comment keeps the keys, until its last row shows
    let mut presses = 0;

    while !draw(&mut merge, 100, 20).contains("row 29") {
        key(&mut merge, KeyCode::Down);
        presses += 1;

        assert_eq!(focus(&merge), Some(Stop::Comment(0, 0)));
        assert!(presses < 80, "the view never reached the comment's end");
    }

    assert!(presses > 10, "{presses}");

    // page up: 10 rows back; ↑: on to the comment's 1st row, then the stop above
    key(&mut merge, KeyCode::PageUp);

    assert_eq!(focus(&merge), Some(Stop::Comment(0, 0)));
    assert!(!draw(&mut merge, 100, 20).contains("row 29"));

    let mut back = 0;

    while focus(&merge) == Some(Stop::Comment(0, 0)) && back < 80 {
        key(&mut merge, KeyCode::Up);
        draw(&mut merge, 100, 20);
        back += 1;
    }

    assert!(back > 5, "{back}");
    assert_eq!(focus(&merge), Some(Stop::NewComment));

    // ↓ from the comment's end: the next comment, all of it in view
    merge.tab().unwrap().focus = Some(Stop::Comment(0, 0));
    draw(&mut merge, 100, 20);

    for _ in 0..presses {
        key(&mut merge, KeyCode::Down);
        draw(&mut merge, 100, 20);
    }

    key(&mut merge, KeyCode::Down);
    let text = draw(&mut merge, 100, 20);

    assert_eq!(focus(&merge), Some(Stop::Comment(1, 0)));
    assert!(text.contains("why?"), "{text}");
}

#[test]
fn page_down_scrolls_through_a_long_description() {
    let mut fixture = pr();

    fixture.body = tall(40);
    let mut merge = with(fixture);

    key(&mut merge, KeyCode::Char('>'));
    merge.tab().unwrap().focus = Some(Stop::Body);
    let text = draw(&mut merge, 100, 20);

    assert!(text.contains("row 0") && !text.contains("row 12"), "{text}");

    key(&mut merge, KeyCode::PageDown);
    let text = draw(&mut merge, 100, 20);

    assert_eq!(focus(&merge), Some(Stop::Body));
    assert!(text.contains("row 12") && !text.contains("row 0\n"), "{text}");

    key(&mut merge, KeyCode::PageUp);

    assert!(draw(&mut merge, 100, 20).contains("row 0"));
}
