use crate::engine::store::Kind;
use crate::features::chat::tests::sections::Scene;

fn error(scene: &mut Scene, message: &str) {
    scene.push(Kind::Error {
        message: message.into(),
    });
}

#[test]
fn the_sandbox_is_1_hairline_per_turn_with_every_path_under_it() {
    let mut scene = Scene::new();

    error(
        &mut scene,
        "the sandbox blocked /repo/.claude/agents · the thread's access: quick menu, w",
    );
    error(
        &mut scene,
        "the sandbox blocked /home/me/.cargo/config · the thread's access: quick menu, w",
    );
    let text = scene.text();

    assert!(text.contains("ada ran into the sandbox at 2 places"), "{text}");
    assert!(
        !text.contains("stopped") && !text.contains("enter: send again"),
        "{text}"
    );
    assert_eq!(text.matches("sandbox").count(), 1, "{text}");
}

#[test]
fn a_loop_of_1_call_is_a_hairline_that_opens_to_what_to_do() {
    let mut scene = Scene::new();

    error(
        &mut scene,
        "ada made the same Bash call 4 times in a row: stuck? a message steers it",
    );

    let closed = scene.text();

    scene.toggle_note();
    let open = scene.text();

    assert!(
        closed.contains("ada made the same Bash call 4 times in a row"),
        "{closed}"
    );
    assert!(!closed.contains("a message steers it"), "{closed}");
    assert!(open.contains("a message steers it"), "{open}");
}
