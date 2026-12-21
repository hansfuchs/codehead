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
