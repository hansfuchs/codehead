use unicode_width::UnicodeWidthStr;

use crate::screens::merge::test_support::{draw, pr, with};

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

    assert!(row.trim_start().starts_with('│') && row.ends_with('│'), "{text}");
    assert!(
        row.contains("update branch") && row.contains("merge when ready"),
        "{text}"
    );
}
