use crate::features::chat::tests::sections::Scene;

#[test]
fn prose_shows_as_2_pages_without_marks() {
    let mut scene = Scene::new();

    scene.width = 120;
    scene.edit(
        "docs/threads.md",
        "## Threads\n\nA thread is **one** task.",
        "## Threads\n\nA thread is **one** goal. It has an owner.",
    );

    let rows = scene.rows();

    assert!(rows[0].starts_with("▸ rewrote  threads.md"), "{rows:?}");

    scene.toggle(0);
    let text = scene.text();

    assert!(text.contains("A thread is one task"), "{text}");
    assert!(text.contains("It has an owner"), "{text}");
    assert!(!text.contains("**"), "{text}");
}

/// The 2nd paragraph of a renamed section stands under the new heading, not under the section before.
#[test]
fn a_change_after_a_renamed_heading_is_under_it() {
    let page = |text: &str| super::blocks(text);
    let edits = super::edits(
        &page("## Intro\n\none\n\n## Setup\n\nsame\n\nold"),
        &page("## Intro\n\none\n\n## Install\n\nsame\n\nnew"),
    );

    assert_eq!(edits.last().unwrap().under, "## Install");
}

/// 0 effects logged (0 git repo): 2 edits of 1 file are 2 paragraphs.
#[test]
fn two_hunks_of_a_page_never_run_together() {
    let mut scene = Scene::new();

    scene.width = 120;
    scene.edit("docs/a.md", "The first old.", "The first new.");
    scene.edit("docs/a.md", "The last old.", "The last new.");
    scene.toggle(0);

    let text = scene.text();

    assert!(
        !text
            .lines()
            .any(|row| row.contains("first new") && row.contains("last new")),
        "{text}"
    );
}
