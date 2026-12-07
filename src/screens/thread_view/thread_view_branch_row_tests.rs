use super::checkout_state::CheckoutState;
use super::*;
use crate::domain::landed::Land;
use crate::infra::fixture::sh;
use ratatui::backend::TestBackend;

/// Repo `platform`: its main checkout, 3 task branches (dirty, unpushed, landed); repo
/// `bonfire`: its main checkout. `feat-a` picked.
fn platform_and_bonfire() -> CheckoutState {
    let mut state = CheckoutState::new();
    let checkouts = [
        ("platform", "main", Land::Main),
        ("platform", "feat-a", Land::Dirty(16)),
        ("platform", "feat-b", Land::Unpushed(1)),
        ("platform", "feat-c", Land::Landed),
        ("bonfire", "main", Land::Main),
    ];

    for (i, (repo, branch, land)) in checkouts.into_iter().enumerate() {
        state.checkouts.push(PathBuf::from(format!("/c/{i}")));
        state.checkout_repos.push(repo.into());
        state.checkout_branches.push(branch.into());
        state.checkout_lands.push(Some(land));
    }

    state.checkout = 1;
    state
}

/// The repo tabs count a repo's branches with work left; the branch tabs show them with their
/// dirty files; a repo with 0 work left shows its 1st checkout.
#[test]
fn the_tabs_count_branches_with_work_left_and_their_dirty_files() {
    let mut state = platform_and_bonfire();

    assert_eq!(state.repos(), ["platform", "bonfire"]);
    assert_eq!(state.repo_labels(), ["platform 2", "bonfire"]);
    assert_eq!(state.branch_labels(), ["feat-a 16", "feat-b"]);
    assert!(state.branch_row());

    // bonfire: its main checkout, 1 branch tab, 0 branch to pick
    assert_eq!(state.checkout_of_repo(1), Some(4));

    state.checkout = 4;

    assert_eq!(state.repo(), 1);
    assert_eq!(state.branch_labels(), ["main"]);
    assert!(state.branch_row());
    assert!(!state.branch_pick());
    assert_eq!(
        state.checkout_of_repo(0),
        Some(1),
        "platform: its 1st branch with work left"
    );

    // the picked checkout shows, work left or not
    state.checkout = 3;

    assert_eq!(state.repo_labels(), ["platform 3", "bonfire"]);
    assert_eq!(state.branch_labels(), ["feat-a 16", "feat-b", "feat-c"]);
}

/// A thread in repo `alpha` with 2 worktrees of it (`f1`, `f2`) as checkouts.
fn three_branches(name: &str) -> (View, PathBuf) {
    let root = std::env::temp_dir().join(format!("codehead-branchrow-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let alpha = root.join("alpha");

    std::fs::create_dir_all(&alpha).unwrap();
    sh(
        &alpha,
        "git init -q -b main && git commit -q --allow-empty -m 1 && git worktree add -q -b f1 ../f1 && git worktree add -q -b f2 ../f2",
    );

    let mut thread = store::Thread::new(name, "task", &alpha, vec!["ada".into()]);

    for branch in ["f1", "f2"] {
        thread.checkouts.push(store::Checkout {
            dir: root.join(branch).display().to_string(),
            branch: None,
        });
    }

    thread.checkouts_pruned = true;
    std::fs::create_dir_all(store::thread_dir(&thread.id)).unwrap();
    thread.save().unwrap();
    let (tx, _rx) = crate::infra::bus::channel();
    let mut view = View::new(&thread.id, &alpha, name, tx);

    view.set_pane(Pane::Changes);
    view.panes.prompt_focus = false;

    (view, root)
}

fn screen(view: &mut View) -> String {
    let mut term = Terminal::new(TestBackend::new(120, 30)).unwrap();

    term.draw(|frame| view.draw(frame)).unwrap();
    let buf = term.backend().buffer().clone();

    (0..buf.area.height)
        .map(|y| {
            (0..buf.area.width)
                .map(|x| buf[(x, y)].symbol().to_string())
                .collect::<String>()
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn press(view: &mut View, code: KeyCode) {
    view.key(KeyEvent::new(code, KeyModifiers::NONE));
}

/// 1 repo, 3 branches: 1 repo tab (`alpha 3`), the branch tabs under it; ↑ from the diff: the
/// branch tabs, ←→ a branch, ↑ the repo tabs, ↓ the branch tabs, ↓ the changes; a click on a
/// branch tab picks it.
#[test]
fn the_branch_tabs_pick_a_checkout_of_the_repo() {
    let _g = crate::engine::ENV_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let (mut view, root) = three_branches("keys");
    let text = screen(&mut view);
    let rows: Vec<&str> = text.lines().collect();
    let repo = rows.iter().position(|row| row.contains("repo")).unwrap();

    assert!(rows[repo].contains("alpha 3"), "{text}");
    assert!(
        rows[repo + 1].contains("branch") && rows[repo + 1].contains("main") && rows[repo + 1].contains("f2"),
        "{text}"
    );
    assert_eq!(view.panes.changes.dir(), root.join("f2"), "the newest worktree");

    press(&mut view, KeyCode::Up);

    assert!(view.checkout_state.repo_focus && view.checkout_state.branch_focus);
    assert!(screen(&mut view).contains("←→: branch"));

    press(&mut view, KeyCode::Left);

    assert_eq!(view.panes.changes.dir(), root.join("f1"));

    press(&mut view, KeyCode::Up);

    assert!(view.checkout_state.repo_focus && !view.checkout_state.branch_focus);

    press(&mut view, KeyCode::Down);

    assert!(view.checkout_state.branch_focus);

    press(&mut view, KeyCode::Down);

    assert!(!view.checkout_state.repo_focus && !view.checkout_state.branch_focus);

    let _ = screen(&mut view);
    let tab = view.checkout_state.branch_tabs.rect_of(0).unwrap();

    view.mouse(MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column: tab.x + 1,
        row: tab.y,
        modifiers: KeyModifiers::NONE,
    });

    assert_eq!(view.panes.changes.dir(), root.join("alpha"));
    assert!(view.checkout_state.branch_focus);

    let _ = store::delete(&view.id);
    let _ = std::fs::remove_dir_all(root);
}

/// 1 repo, 1 branch: the branch row shows the branch, so the owner sees which one the
/// changes view reads; ↑ from the diff: the repo tabs (0 branch to pick).
#[test]
fn one_branch_shows_its_branch_row() {
    let _g = crate::engine::ENV_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let root = std::env::temp_dir().join(format!("codehead-branchrow-one-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let alpha = root.join("alpha");

    std::fs::create_dir_all(&alpha).unwrap();
    sh(&alpha, "git init -q -b fix/solo && git commit -q --allow-empty -m 1");

    let thread = store::Thread::new("solo", "task", &alpha, vec!["ada".into()]);

    std::fs::create_dir_all(store::thread_dir(&thread.id)).unwrap();
    thread.save().unwrap();
    let (tx, _rx) = crate::infra::bus::channel();
    let mut view = View::new(&thread.id, &alpha, "solo", tx);

    view.set_pane(Pane::Changes);
    view.panes.prompt_focus = false;
    let text = screen(&mut view);
    let rows: Vec<&str> = text.lines().collect();
    let repo = rows.iter().position(|row| row.contains("repo")).unwrap();

    assert!(rows[repo].contains("alpha"), "{text}");
    assert!(
        rows[repo + 1].contains("branch") && rows[repo + 1].contains("fix/solo"),
        "{text}"
    );
    assert!(!view.checkout_state.branch_pick());

    let _ = store::delete(&view.id);
    let _ = std::fs::remove_dir_all(root);
}
