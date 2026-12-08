use ratatui::crossterm::event::{KeyCode, KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
use unicode_width::UnicodeWidthStr;

use crate::screens::merge::test_support::{draw, key, pr, with};
use crate::screens::merge::{Act, Stop, Sub};

fn rows_of(text: &str) -> Vec<&str> {
    text.lines().map(str::trim_end).collect()
}

fn row_with<'rows>(rows: &[&'rows str], text: &str) -> (usize, &'rows str) {
    let Some(at) = rows.iter().position(|row| row.contains(text)) else {
        panic!("{text} missing:\n{}", rows.join("\n"));
    };

    (at, rows[at])
}

#[test]
fn a_long_title_wraps_under_the_text_after_its_prefix() {
    let mut long = pr();

    long.title = format!("feat(infra): {}", "word ".repeat(30).trim_end());
    let mut merge = with(long);

    let text = draw(&mut merge, 120, 40);

    let rows = rows_of(&text);
    let (first, row) = row_with(&rows, "feat(infra): word");
    let hang = row.find("word").unwrap();

    assert!(
        rows[first + 1].starts_with(&format!("{}word", " ".repeat(hang))),
        "{text}"
    );
    assert!(!rows[first + 1].contains("feat"), "{text}");
}

#[test]
fn every_part_ends_on_the_width_of_the_comments() {
    let mut long = pr();

    long.title = "word ".repeat(40);
    long.head = "feat/".to_string() + &"long-branch-name-".repeat(8);
    long.labels = (0..12)
        .map(|i| crate::infra::gh::Label {
            name: format!("label-number-{i}"),
            color: "d73a4a".into(),
        })
        .collect();
    let mut merge = with(long);

    let text = draw(&mut merge, 160, 60);

    // 1 column in, 84 columns of text: 0 row runs past column 85
    let widest = rows_of(&text).iter().map(|row| row.width()).max().unwrap();

    assert!(widest <= 85, "{widest} columns:\n{text}");
    assert!(text.contains("label-number-11"), "{text}");
}

#[test]
fn the_size_has_its_row_under_the_branches_and_the_labels_a_blank_row_over_them() {
    let mut merge = with(pr());

    let text = draw(&mut merge, 100, 40);

    let rows = rows_of(&text);
    let (branches, _) = row_with(&rows, "main ← feat/x");
    let (size, row) = row_with(&rows, "+0 −0 · 0 files · 0 commits");
    let (labels, _) = row_with(&rows, " bug × ");

    assert_eq!(size, branches + 1, "{text}");
    assert!(!row.contains("main"), "{text}");
    assert_eq!(rows[size + 1], "", "{text}");
    assert_eq!(labels, size + 2, "{text}");
}

#[test]
fn the_status_dropdown_sits_in_the_actions_box() {
    let mut merge = with(pr());

    let text = draw(&mut merge, 100, 40);

    let rows = rows_of(&text);
    let (_, row) = row_with(&rows, "open ▾");

    assert!(
        row.trim_start().starts_with('▌') && !text.contains('│'),
        "a solid panel, 0 border: {text}"
    );
    assert!(
        row.contains("update branch") && row.contains("merge when ready"),
        "{text}"
    );
}

const FOLDED: &str =
    "intro [docs](https://x.dev/docs)\n\n<details>\n<summary>Walkthrough</summary>\n\nhidden text\n\n</details>";

fn click(merge: &mut crate::screens::merge::Merge, text: &str, on: &str) -> Act {
    let rows = rows_of(text);
    let (y, row) = row_with(&rows, on);
    let x = row[..row.find(on).unwrap()].width();

    merge.mouse(MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column: x as u16,
        row: y as u16,
        modifiers: KeyModifiers::NONE,
    })
}

#[test]
fn a_details_block_of_a_comment_is_closed_until_a_click_or_space() {
    let mut folded = pr();

    folded.threads[0].root.body = FOLDED.into();
    let mut merge = with(folded);
    let text = draw(&mut merge, 100, 40);

    assert!(
        text.contains("▶ Walkthrough") && !text.contains("hidden text"),
        "{text}"
    );

    // a click on the summary: open, its comment has the focus
    assert_eq!(click(&mut merge, &text, "Walkthrough"), Act::None);

    let text = draw(&mut merge, 100, 40);

    assert!(text.contains("▼ Walkthrough") && text.contains("hidden text"), "{text}");
    assert!(text.contains("space: fold"), "{text}");

    // space: every fold of the comment flips
    key(&mut merge, KeyCode::Char(' '));

    let text = draw(&mut merge, 100, 40);

    assert!(
        text.contains("▶ Walkthrough") && !text.contains("hidden text"),
        "{text}"
    );
}

#[test]
fn a_link_in_a_comment_opens_on_a_click() {
    let mut linked = pr();

    linked.threads[0].root.body = FOLDED.into();
    let mut merge = with(linked);
    let text = draw(&mut merge, 100, 40);

    assert_eq!(
        click(&mut merge, &text, "docs"),
        Act::Toast("open https://x.dev/docs".into())
    );
}

#[test]
fn the_description_folds_too() {
    let mut folded = pr();

    folded.body = FOLDED.into();
    let mut merge = with(folded);

    key(&mut merge, KeyCode::Char('>'));

    let text = draw(&mut merge, 100, 40);

    assert!(
        text.contains("▶ Walkthrough") && !text.contains("hidden text"),
        "{text}"
    );

    click(&mut merge, &text, "Walkthrough");

    let text = draw(&mut merge, 100, 40);

    assert!(text.contains("▼ Walkthrough") && text.contains("hidden text"), "{text}");
}

#[test]
fn a_resolved_thread_shows_its_1st_comment_head_until_space() {
    let mut resolved = pr();

    resolved.threads[1].resolved = true;
    let mut merge = with(resolved);
    let text = draw(&mut merge, 100, 40);

    assert!(text.contains("resolved · 2 comments"), "{text}");
    assert!(!text.contains("why?") && !text.contains("because"), "{text}");

    click(&mut merge, &text, "resolved · 2 comments");

    let text = draw(&mut merge, 100, 40);

    assert!(text.contains("why?") && text.contains("because"), "{text}");

    key(&mut merge, KeyCode::Char(' '));

    let text = draw(&mut merge, 100, 40);

    assert!(!text.contains("because"), "{text}");
}

#[test]
fn a_thread_on_the_diff_keeps_its_file_and_line_on_a_row_of_their_own() {
    let mut deep = pr();
    let path = format!("{}/conversation.rs", "src/screens/merge/overview".repeat(4));

    deep.threads[1].path = Some(path);
    deep.threads[1].line = Some(120);
    let mut merge = with(deep);

    let text = draw(&mut merge, 100, 40);

    let rows = rows_of(&text);
    let (_, row) = row_with(&rows, "conversation.rs:120");

    assert!(row.trim_start().starts_with('…'), "{text}");
    assert!(row.width() <= 84, "{text}");
}

#[test]
fn a_comment_github_hides_shows_its_head_until_space() {
    let mut hidden = pr();

    hidden.threads[0].root.minimized = "outdated".into();
    hidden.threads[0].root.reactions = vec![("THUMBS_UP".into(), 2), ("ROCKET".into(), 1)];
    let mut merge = with(hidden);
    let text = draw(&mut merge, 100, 40);

    assert!(
        text.contains("hidden: outdated") && !text.contains("looks off"),
        "{text}"
    );

    click(&mut merge, &text, "hidden: outdated");
    let text = draw(&mut merge, 100, 40);

    assert!(text.contains("looks off"), "{text}");

    // a wide emoji takes 2 cells of the test screen
    assert!(text.contains("👍  2  🚀  1"), "{text}");

    key(&mut merge, KeyCode::Char(' '));

    let text = draw(&mut merge, 100, 40);

    assert!(!text.contains("looks off"), "{text}");
}

#[test]
fn a_thread_on_the_diff_shows_the_last_rows_of_its_hunk() {
    let mut on_diff = pr();

    on_diff.threads[1].hunk = "@@ -1,6 +1,6 @@\n one\n two\n three\n-old\n+new".into();
    let mut merge = with(on_diff);

    let text = draw(&mut merge, 100, 40);

    let rows = rows_of(&text);
    let (place, _) = row_with(&rows, "src/x.rs:4");
    let shown: Vec<&str> = rows[place + 1..place + 5].iter().map(|row| row.trim()).collect();

    assert_eq!(shown, ["two", "three", "-old", "+new"], "{text}");
    assert!(!text.contains("@@"), "{text}");
}

/// A wide view: 2 tabs; the description left, the comments right of it, each under its label
/// and with a scroll of its own.
#[test]
fn a_wide_view_shows_the_description_left_of_the_comments() {
    let mut merge = with(pr());

    let text = draw(&mut merge, 180, 40);

    let rows = rows_of(&text);
    let (_, tabs) = row_with(&rows, " overview ");
    let (_, body) = row_with(&rows, "the body");
    let (_, comment) = row_with(&rows, "looks off");

    assert!(tabs.contains(" changes ") && !tabs.contains("comments"), "{text}");
    assert!(rows[0..3].iter().any(|row| row.contains("comments 2")), "{text}");
    assert!(body.find("the body").unwrap() < 86, "{text}");
    assert!(comment.find("looks off").unwrap() >= 87, "{text}");
    assert!(merge.stops().contains(&Stop::Body) && merge.stops().contains(&Stop::NewComment));

    // the wheel over the comments: their pane scrolls, the description stays
    let wheel = |column| MouseEvent {
        kind: MouseEventKind::ScrollDown,
        column,
        row: 10,
        modifiers: KeyModifiers::NONE,
    };

    merge.mouse(wheel(120));

    assert_eq!(merge.tab_ref().map(|tab| (tab.scroll, tab.scroll_right)), Some((0, 3)));

    merge.mouse(wheel(20));

    assert_eq!(merge.tab_ref().map(|tab| (tab.scroll, tab.scroll_right)), Some((3, 3)));
    assert_eq!(Sub::Description.step(1, true), Sub::Changes);
    assert_eq!(Sub::Changes.step(-1, true), Sub::Comments);
}

/// Under the 2 panes' width: the 3 views, 1 at a time.
#[test]
fn a_narrow_view_keeps_the_3_views() {
    let mut merge = with(pr());

    let text = draw(&mut merge, 170, 40);

    let rows = rows_of(&text);
    let (_, tabs) = row_with(&rows, " comments 2 ");

    assert!(tabs.contains(" description ") && tabs.contains(" changes "), "{text}");
    assert!(
        !text.contains("the body") && !merge.stops().contains(&Stop::Body),
        "{text}"
    );
}
