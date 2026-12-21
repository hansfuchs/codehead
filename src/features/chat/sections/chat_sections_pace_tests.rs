use super::pace;
use crate::features::chat::tests::sections::Scene;
use serde_json::json;

#[test]
fn a_command_that_ran_3_times_alike_tells_how_long_it_mostly_takes() {
    let usual = [50_000, 52_000, 55_000];

    assert_eq!(pace(&usual, 38_000), Some(("mostly takes 52s".into(), 78_000)));
    assert_eq!(
        pace(&usual, 96_000),
        Some(("longer than usual, it mostly takes 52s".into(), 0))
    );
    assert_eq!(pace(&[50_000, 52_000], 10_000), None, "2 runs are no habit");
    assert_eq!(pace(&[10_000, 52_000, 55_000], 10_000), None, "runs too unlike");

    let mut scene = Scene::new();

    scene.push(crate::engine::store::Kind::TurnStart);

    for _ in 0..3 {
        scene.bash("cargo build", "Finished");
    }

    scene.start("Bash", json!({ "command": "cargo build" }));
    let rows = scene.rows();

    assert!(
        rows.last()
            .is_some_and(|row| row.contains("checking  build  longer than usual, it mostly takes 2s")),
        "{rows:?}"
    );
}
