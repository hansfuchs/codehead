use super::*;
use crate::infra::fixture::{sh, temp_dir};

#[test]
fn a_deleted_tracked_file_is_not_listed() {
    let dir = temp_dir("files-gone");

    sh(
        &dir,
        "git init -q && git config user.email t@t && git config user.name t && echo a > a.rs && echo b > b.rs && git add -A && git commit -qm init && rm a.rs",
    );

    let files = load("files-gone", &dir);

    assert_eq!(
        files.iter().map(|entry| entry.path.clone()).collect::<Vec<_>>(),
        [dir.join("b.rs")]
    );

    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn two_writes_in_the_same_second_have_their_own_stamp() {
    let dir = temp_dir("files-stamp");
    let file = dir.join("a.txt");

    std::fs::write(&file, "one").unwrap();
    let before = stamp(&file);

    std::fs::write(&file, "three").unwrap();

    assert_ne!(stamp(&file), before);

    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn the_context_menu_opens_at_the_cursors_row() {
    let mut view = View::attachments(Path::new("/tmp"));

    view.list = Rect::new(0, 0, 40, 20);
    view.drawn = vec![(3, Row::File(7)), (9, Row::File(2))];
    view.at = 2;

    let crate::ui::context_menu::Place::At(place) = view.ctx_place() else {
        panic!("at the row")
    };

    assert_eq!(place.y, 9);
}

#[test]
fn a_preview_without_text_forgets_the_last_text() {
    let mut select = text_select::TextSelect::default();

    select.drawn = true;
    select.copied = Some("copied 5 chars".into());
    select.forget();

    assert!(!select.drawn && select.copied.is_some());
}
