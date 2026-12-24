use crate::engine::store::effect::Head;
use crate::features::chat::tests::sections::{Scene, head};

#[test]
fn a_commit_is_its_subject_and_size() {
    let mut scene = Scene::new();

    scene.saw(
        "git commit -m x",
        "",
        head(Head {
            commit: true,
            commits: 1,
            hash: "a65ed3f".into(),
            subject: "Every search is the same box".into(),
            files: 56,
            add: 766,
            del: 497,
            ..Head::default()
        }),
    );

    assert_eq!(
        scene.rows(),
        ["▸ committed  Every search is the same box  56 files  +766 −497  2s"]
    );

    scene.toggle(0);

    assert!(scene.text().contains("a65ed3f"), "{}", scene.text());
}

#[test]
fn what_came_from_git_is_not_an_edit() {
    let mut scene = Scene::new();

    scene.saw(
        "git merge main",
        "",
        head(Head {
            commits: 3,
            branch: "main".into(),
            files: 4,
            ..Head::default()
        }),
    );

    let rows = scene.rows();

    assert!(rows[0].starts_with("▸ took  3 commits"), "{rows:?}");
}

#[test]
fn a_merge_names_what_it_merged() {
    let of = |command: &str| super::programs(command).first().and_then(super::source);

    assert_eq!(of("git merge --no-ff feat -m 'Merge it'").as_deref(), Some("feat"));
    assert_eq!(of("git merge -m 'Merge it' feat").as_deref(), Some("feat"));
    assert_eq!(of("git -C dir pull"), None);
    assert_eq!(of("git pull origin main").as_deref(), Some("main"));
}
