use super::*;

fn values(text: &str) -> Vec<(String, u32, Option<u32>)> {
    letter(text)
        .scores
        .into_iter()
        .map(|score| (score.name, score.value, score.of))
        .collect()
}

#[test]
fn a_line_of_scores_is_a_table() {
    let text = "Round 7.\n\nScores: AI fatigue prevention 10 (was 10) · Developer experience 9 (was 8) · Look 7/10";

    assert_eq!(
        values(text),
        [
            ("AI fatigue prevention".to_string(), 10, None),
            ("Developer experience".to_string(), 9, None),
            ("Look".to_string(), 7, Some(10)),
        ]
    );
}

#[test]
fn the_head_of_a_line_says_what_scores_are_out_of() {
    let found = values("Scores, out of 10: fatigue 5, look 8, fit 9");

    assert_eq!(found.iter().map(|(_, _, of)| *of).collect::<Vec<_>>(), [Some(10); 3]);
}

#[test]
fn a_list_of_scores_is_a_table() {
    let scaled = letter("Read it all.\n- facts 7/10\n- recipes: 6/10\n- style 9/10\n\nFix the first.");
    let headed = letter("RATINGS\n1. Facts: 7. Findings 1, 2.\n2. Recipes: 7. One is wrong.\n3. Style: 9.");

    assert_eq!(scaled.scores.len(), 3);
    assert_eq!(scaled.points(), 0);
    assert_eq!(headed.scores.len(), 3);
    assert_eq!(headed.points(), 2, "{:?}", headed.blocks);
}

#[test]
fn counts_are_no_scores() {
    for text in [
        "Round 3 is done: 5 files, 3 tests, 2 docs",
        "- step 1\n- step 2\n- step 3",
        "Scores: none yet, ask again",
        "- src/main.rs 12\n- src/lib.rs 9\n- src/a.rs 3",
        "- checks 3 of 5 ran\n- files 2 of 9 read\n- pages 1 of 4 open",
        "Scores: fatigue 5, look 8",
    ] {
        assert_eq!(values(text), [], "{text}");
    }
}

#[test]
fn the_subject_is_the_first_sentence() {
    let cut = letter("Round 3 is done. `just check` passes: 1894 tests.");
    let whole = letter("**The live view is ready**\n\nI rebuilt it.");

    assert_eq!(cut.subject, "Round 3 is done");
    assert_eq!(cut.blocks.len(), 1);
    assert_eq!(whole.subject, "The live view is ready");
    assert_eq!(whole.blocks, [Block::Text("I rebuilt it.".into())]);
}

#[test]
fn a_list_is_its_points() {
    let found = letter(
        "Two holes\n\nBlocks:\n- **U1** The pause is long. It locks the file.\n  Fix: shorter.\n- U2 · The wheel throws you out\n\nRest.",
    );

    assert_eq!(
        found.blocks,
        [
            Block::Text("Blocks:".into()),
            Block::Point(Point {
                name: "U1".into(),
                title: "The pause is long".into(),
                detail: "It locks the file.\nFix: shorter.".into(),
            }),
            Block::Point(Point {
                name: "U2".into(),
                title: "The wheel throws you out".into(),
                detail: String::new(),
            }),
            Block::Text("Rest.".into()),
        ]
    );
}

#[test]
fn a_list_in_code_stays_text() {
    let found = letter("Look\n```\n- a\n- b\n```\n1999 was a year. 12 files changed.");

    assert_eq!(found.points(), 0, "{:?}", found.blocks);
}

#[test]
fn a_letter_that_is_only_a_list_keeps_all_its_points() {
    let found = letter("1. Fix the mark\n2. Count the lines");

    assert_eq!(found.points(), 2, "{:?}", found.blocks);
}

#[test]
fn prose_that_starts_with_a_number_or_a_code_is_no_point() {
    let found = letter("Done.\n**3 files** changed.\nV8 is fast.\nS3 bucket is public.\nU1: a real one");

    assert_eq!(found.points(), 1, "{:?}", found.blocks);
}
