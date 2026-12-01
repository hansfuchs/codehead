use super::*;

#[test]
fn main_checkout_worktree_and_detached_head() {
    let root = std::env::temp_dir().join(format!("codehead-workspot-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);

    // the main checkout: .git/ with HEAD on a branch
    let main = root.join("app");

    std::fs::create_dir_all(main.join(".git/worktrees/wt")).unwrap();
    std::fs::write(main.join(".git/HEAD"), "ref: refs/heads/feat/x\n").unwrap();

    assert_eq!(
        spot(&main.join("src").join(".."), None).branch.as_deref(),
        Some("feat/x")
    );

    let app = spot(&main, None);

    assert_eq!(
        app,
        Spot {
            repo: "app".into(),
            branch: Some("feat/x".into()),
            worktree: false
        }
    );

    // a linked worktree: .git file → its git dir, detached
    let work_tree = root.join("wt");

    std::fs::create_dir_all(&work_tree).unwrap();
    std::fs::write(
        work_tree.join(".git"),
        format!("gitdir: {}\n", main.join(".git/worktrees/wt").display()),
    )
    .unwrap();
    std::fs::write(main.join(".git/worktrees/wt/HEAD"), "0123456789abcdef\n").unwrap();

    assert_eq!(
        spot(&work_tree, None),
        Spot {
            repo: "app".into(),
            branch: Some("@0123456".into()),
            worktree: true
        }
    );

    // 0 git: the dir's name, 0 branch
    let plain = root.join("plain");

    std::fs::create_dir_all(&plain).unwrap();

    assert_eq!(
        spot(&plain, Some("main".into())),
        Spot {
            repo: "plain".into(),
            branch: None,
            worktree: false
        }
    );

    let text: String = spans(&[spot(&main, None), spot(&work_tree, None)], 80)
        .iter()
        .map(|span| span.content.to_string())
        .collect();

    assert_eq!(text, "app ⎇ feat/x, app ⎇ @0123456 (worktree)");

    let _ = std::fs::remove_dir_all(&root);
}

fn text_in(spots: &[Spot], width: usize) -> String {
    spans(spots, width)
        .iter()
        .map(|span| span.content.to_string())
        .collect()
}

#[test]
fn a_narrow_row_gets_shorter_in_steps_and_never_cuts_mid_word() {
    let spots = [
        Spot {
            repo: "codehead".into(),
            branch: Some("main".into()),
            worktree: false,
        },
        Spot {
            repo: "bonfire".into(),
            branch: Some("fix/prompt-hint-row-fit".into()),
            worktree: true,
        },
    ];

    let rows = [61, 50, 20, 12].map(|width| text_in(&spots, width));

    assert_eq!(rows[0], "codehead ⎇ main, bonfire ⎇ fix/prompt-hint-row-fit (worktree)");
    assert_eq!(rows[1], "codehead ⎇ main, bonfire ⎇ fix/prompt-hint-row-fit");
    assert_eq!(rows[2], "codehead ⎇ main, +1");
    assert_eq!(rows[3], "codehead ⎇ m…, +1");
}
