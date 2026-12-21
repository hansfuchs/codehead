use super::*;
use crate::engine::store::Kind;
use crate::features::chat::Look;
use crate::features::chat::tests::sections::Scene;

fn send(scene: &mut Scene, from: &str, to: &str, text: &str) {
    scene.push(Kind::Prompt {
        from: from.into(),
        to: vec![to.into()],
        text: text.into(),
    });
}

const FIRST: &str = "Seven holes are left.\n\nRATINGS\n1. Facts: 7\n2. Fatigue: 6\n3. Looks: 8\n";
const SECOND: &str = "Two holes are left.\n\nRATINGS\n1. Facts: 9 of 10\n2. Fatigue: 8 of 10\n3. Looks: 8 of 10\n";

#[test]
fn a_review_shows_its_subject_and_how_the_scores_moved() {
    for look in [Look::Lines, Look::Bubbles] {
        let mut scene = Scene::new();

        scene.look = look;
        scene.width = 120;
        send(&mut scene, "bob", "ada", FIRST);
        send(&mut scene, "cleo", "ada", FIRST);
        send(&mut scene, "bob", "ada", SECOND);

        let rows = scene.rows();

        assert!(
            rows[0].starts_with("▸ bob  to ada  Seven holes are left") && rows[0].contains("scores 21"),
            "{rows:?}"
        );
        assert!(rows[2].contains("21 → 25 of 30"), "not cleo's: {rows:?}");

        scene.toggle(2);
        let text = scene.text();
        let facts = text.lines().find(|row| row.contains("Facts")).expect(&text);

        assert!(
            facts.contains('7') && facts.contains('9') && facts.contains('━'),
            "{text}"
        );
    }
}

#[test]
fn points_are_an_outline_and_a_text_is_cut() {
    let points: Vec<String> = (1..=12)
        .map(|i| format!("- **U{i}** The row {i} is wrong. It says {i} and means more.\n"))
        .collect();
    let long: Vec<String> = (0..20).map(|i| format!("line {i}  \n")).collect();
    let (points, long) = (points.concat(), long.concat());
    let mut scene = Scene::new();

    send(&mut scene, "bob", "ada", &format!("Read this.\n\n{points}\n{long}"));

    assert!(scene.rows()[0].contains("12 points"), "{:?}", scene.rows());

    scene.toggle(0);
    let text = scene.text();

    assert!(text.contains("7 more points") && !text.contains("The row 9"), "{text}");
    assert!(text.contains("more lines") && !text.contains("line 19"), "{text}");

    scene.part(0, MORE_POINTS);

    assert!(scene.text().contains("The row 12"), "{}", scene.text());
}

/// On a small screen 2 agents need no `to`; what goes to the owner is open.
#[test]
fn a_narrow_row_drops_the_one_it_is_for() {
    let mut scene = Scene::new();

    scene.width = 60;
    send(&mut scene, "bob", "ada", "Take the build.");

    assert!(
        scene.rows()[0].starts_with("▸ bob  Take the build"),
        "{:?}",
        scene.rows()
    );

    let mut scene = Scene::new();

    send(&mut scene, "bob", "owner", "The build is red.\n\nMore words.");

    assert!(scene.text().contains("More words."), "{}", scene.text());
}
