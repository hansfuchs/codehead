use crate::features::chat::tests::sections::Scene;

const OLD: &str = "fn area() {\n    let width = 1;\n    draw(width);\n}";
const NEW: &str = "fn area() {\n    let width = 2;\n    draw(width);\n}";

/// The columns of NEEDLES in the 1 row that has them all.
fn beside(text: &str, needles: &[&str]) -> Option<Vec<usize>> {
    text.lines()
        .find(|row| needles.iter().all(|needle| row.contains(needle)))
        .map(|row| needles.iter().filter_map(|needle| row.find(needle)).collect())
}

#[test]
fn hunks_stand_side_by_side_where_there_is_room() {
    let mut scene = Scene::new();
    let needles = ["let width = 1;", "let width = 2;"];

    scene.edit("src/a.rs", OLD, NEW);
    scene.toggle(0);
    scene.width = 120;

    let columns = beside(&scene.text(), &needles).unwrap_or_else(|| panic!("{}", scene.text()));

    assert!(columns[0] < columns[1], "old left, new right");

    scene.width = 70;

    assert_eq!(beside(&scene.text(), &needles), None, "{}", scene.text());
}

#[test]
fn a_long_line_wraps_with_a_mark() {
    let mut scene = Scene::new();
    let long = format!("let words = \"{}\";", "word ".repeat(30));

    scene.width = 60;
    scene.edit("src/a.rs", "let words = 0;", &long);
    scene.toggle(0);

    assert!(scene.text().contains('↳'), "{}", scene.text());
}
