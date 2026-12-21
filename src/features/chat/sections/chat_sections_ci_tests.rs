use crate::features::chat::tests::sections::Scene;

fn red(error: &str) -> String {
    format!("rust\tfail\t1m0s\thttps://x/1\nsite\tpass\t55s\thttps://x/2\n\nerror: {error}\n  --> src/a.rs:3:5\n")
}

#[test]
fn a_red_run_tells_the_causes_of_the_last_look_only() {
    let mut scene = Scene::new();

    scene.bash("gh pr checks 12", &red("the old cause"));
    scene.bash("gh pr checks 12", &red("the new cause"));
    scene.toggle(0);

    let text = scene.text();

    assert!(text.contains("1 of 2 green"), "{text}");
    assert!(text.contains("the new cause"), "{text}");
    assert!(!text.contains("the old cause"), "{text}");
}

#[test]
fn a_later_look_with_another_red_job_drops_the_old_cause() {
    let mut scene = Scene::new();

    scene.bash("gh pr checks 12", &red("the old cause"));
    scene.bash(
        "gh pr checks 12",
        "rust\tpass\t1m0s\thttps://x/1\nsite\tfail\t55s\thttps://x/2\n",
    );

    let rows = scene.rows();

    assert!(rows[0].contains("site: failed"), "{rows:?}");
    assert!(!rows[0].contains("the old cause"), "{rows:?}");
}
