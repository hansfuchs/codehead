//! Marks, comments and git steps land on the hunk and the line they are shown at.

use super::*;
use crate::domain::changes::commits::fixture::{drop, out, repo, sh};

/// The view's cursor on the row that holds PAT.
fn at_row(view: &mut View, pat: &str) {
    view.build(120);
    view.at = row_of(&text(view), pat);
}

/// `x.txt` (30 lines) committed with 3 changed places in the worktree.
fn three_hunks(name: &str) -> std::path::PathBuf {
    let dir = repo(name);

    sh(&dir, "seq 1 30 > x.txt && git commit -qam long");
    sh(
        &dir,
        "sed -i.bak -e '2d' -e 's/^15$/fifteen/' -e 's/^28$/last/' x.txt && rm x.txt.bak",
    );

    dir
}

#[test]
fn a_very_narrow_pane_draws() {
    let mut view = view(parse(DIFF));

    view.scm.shown = true;

    assert_eq!(screen(&mut view, 25, 20).len(), 20);
}

#[test]
fn s_stages_the_hunk_under_a_removed_line_and_on_its_head() {
    let dir = three_hunks("places-stage");
    let mut view = real_view(&dir, "places-stage");

    at_row(&mut view, "fifteen");
    view.at -= 1;

    assert!(text_of(&view, view.at).contains("15"), "the removed line");

    press(&mut view, KeyCode::Char('s'));
    wait_op(&mut view);

    let staged = out(&dir, "git diff --cached x.txt");

    assert!(staged.contains("+fifteen") && !staged.contains("+last"), "{staged}");

    drop(&dir);

    let dir = three_hunks("places-stage-head");
    let mut view = real_view(&dir, "places-stage-head");

    view.at = view
        .layout
        .rows
        .iter()
        .position(|row| matches!(row.body, Body::Hunk(1)))
        .unwrap();
    press(&mut view, KeyCode::Char('s'));
    wait_op(&mut view);

    let staged = out(&dir, "git diff --cached x.txt");

    assert!(staged.contains("+fifteen") && !staged.contains("+last"), "{staged}");

    drop(&dir);
}

fn cursor_hunk(view: &View) -> Option<usize> {
    match view.layout.rows.get(view.at)?.body {
        Body::Hunk(hunk) | Body::Diff(hunk, _) | Body::Side(hunk, ..) => Some(hunk),
        _ => None,
    }
}

#[test]
fn v_goes_to_the_next_hunk_and_unmarks_only_its_own() {
    let dir = three_hunks("places-marks");
    let mut view = real_view(&dir, "places-marks");

    view.marks.clear();

    at_row(&mut view, "fifteen");
    press(&mut view, KeyCode::Char('v'));

    assert_eq!(cursor_hunk(&view), Some(2));

    let file = view.changes.files[view.layout.rows[view.at].file].clone();

    view.marks.clear();
    view.marks.insert(file.path.clone(), file.hash);
    view.toggled.insert(file.path.clone());
    at_row(&mut view, "fifteen");
    press(&mut view, KeyCode::Char('v'));

    assert_eq!(
        (0..3).map(|hunk| view.hunk_reviewed(&file, hunk)).collect::<Vec<_>>(),
        [true, false, true]
    );

    drop(&dir);
}

#[test]
fn a_commit_above_a_change_moves_its_hunk() {
    let dir = repo("places-moved");

    sh(
        &dir,
        "seq 1 30 > x.txt && git commit -qam long && sed -i.bak 's/^28$/last/' x.txt && rm x.txt.bak",
    );
    let mut view = real_view(&dir, "places-moved");
    let before = view.changes.files[0].hunks[0].new;

    sh(
        &dir,
        "cp x.txt keep && git checkout -q x.txt && (echo zero; cat x.txt) > above && mv above x.txt && git commit -qam above && (echo zero; cat keep) > x.txt && rm keep",
    );
    view.refresh(true);

    for _ in 0..300 {
        if view.poll() {
            break;
        }

        std::thread::sleep(Duration::from_millis(20));
    }

    assert_eq!(view.changes.files[0].hunks[0].new, before + 1);

    drop(&dir);
}

#[test]
fn a_comment_sits_under_the_new_line_not_the_removed_one() {
    let mut view = view(parse(DIFF));

    view.id = "changes-places-comment".into();
    view.comment_state.comments.clear();
    view.build(100);
    view.add_comment(
        &[Spot {
            path: "src/a.rs".into(),
            line: 11,
            lines: String::new(),
        }],
        "why 3",
    );
    view.build(100);
    let rows = text(&view);

    assert!(row_of(&rows, "why 3") > row_of(&rows, "let b = 3"), "{rows:#?}");

    let _ = std::fs::remove_dir_all(crate::engine::store::thread_dir("changes-places-comment"));
}
