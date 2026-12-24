//! Files that change under the open tab, saves that fail, clicks and keys on an open input.

use super::tests::{key_event, typed};
use super::*;
use ratatui::{Terminal, backend::TestBackend};

const TWO: &str = "name = \"Two\"\n[[step]]\ntext = \"first\"\n[[step]]\ntext = \"second\"\n";

/// A tab in a repo of its own with sequence `two` open on the rail, and that sequence's file.
fn opened(name: &str, text: &str) -> (SequencesTab, PathBuf) {
    let repo = std::env::temp_dir().join(format!("codehead-sequences-{name}-{}", std::process::id()));
    let dir = repo.join(".codehead/sequences");
    let file = dir.join("two.toml");
    let _ = std::fs::remove_dir_all(&repo);

    std::fs::create_dir_all(repo.join(".git")).unwrap();
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(&file, text).unwrap();
    let mut tab = SequencesTab::new(Some(repo));

    tab.open("two");

    assert!(tab.focus == Focus::Rail, "{:?}", tab.error);

    (tab, file)
}

fn saved(tab: &SequencesTab) -> Sequence {
    Library::load(tab.dir.as_deref()).sequence("two").cloned().unwrap()
}

fn ctrl(letter: char) -> KeyEvent {
    KeyEvent::new(KeyCode::Char(letter), KeyModifiers::CONTROL)
}

#[test]
fn a_file_changed_on_disk_is_read_again_not_overwritten() {
    let _g = crate::engine::ENV_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let (mut tab, file) = opened("stale", TWO);

    std::fs::write(&file, TWO.replace("second", "from the editor")).unwrap();
    tab.key(key_event(KeyCode::Char('g')));

    let refused = tab.error.clone().unwrap_or_default();

    assert!(refused.contains("changed on disk"), "{refused}");
    assert_eq!(saved(&tab).steps[1].text.as_deref(), Some("from the editor"));

    tab.key(key_event(KeyCode::Char('g')));

    assert_eq!(saved(&tab).steps[0].gate, Some(Gate::Flag(true)));
}

#[test]
fn fewer_steps_on_disk_move_the_cursor_to_the_last_one() {
    let _g = crate::engine::ENV_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let (mut tab, file) = opened("shorter", TWO);

    tab.key(key_event(KeyCode::Down));
    std::fs::write(&file, "name = \"Two\"\n[[step]]\ntext = \"first\"\n").unwrap();
    tab.enter();
    tab.key(key_event(KeyCode::Char('g')));

    assert_eq!(tab.node, 0);
    assert_eq!(saved(&tab).steps[0].gate, Some(Gate::Flag(true)));
}

/// The open editor saves into its own step, also when the file got a step above it.
#[test]
fn an_open_editor_finds_its_step_after_the_file_moved_it() {
    let _g = crate::engine::ENV_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let (mut tab, file) = opened("moved", TWO);

    tab.key(key_event(KeyCode::Down));
    tab.key(key_event(KeyCode::Enter));
    typed(&mut tab, " ZZ");
    std::fs::write(
        &file,
        TWO.replacen("[[step]]", "[[step]]\ntext = \"zero\"\n[[step]]", 1),
    )
    .unwrap();
    tab.enter();
    tab.key(ctrl('s'));

    let texts: Vec<_> = saved(&tab).steps.into_iter().filter_map(|node| node.text).collect();

    assert_eq!(texts, ["zero", "first", "second ZZ"]);

    tab.key(key_event(KeyCode::Down));
    tab.key(key_event(KeyCode::Down));
    tab.key(key_event(KeyCode::Enter));
    typed(&mut tab, " lost");
    std::fs::write(&file, TWO).unwrap();
    tab.enter();
    tab.key(ctrl('s'));

    assert!(tab.editor.is_some(), "the step is gone: the text stays in the editor");
    assert_eq!(saved(&tab).steps.len(), 2);
}

#[test]
fn a_rename_that_cannot_save_says_so_and_keeps_the_question() {
    let _g = crate::engine::ENV_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let (mut tab, file) = opened("rename", TWO);
    let what = Ask::RenameSequence;

    tab.ask = Some((what.clone(), input(true, "name", "Other")));
    std::fs::write(&file, "steps = 3").unwrap();
    tab.lib = Library::load(tab.dir.as_deref());
    tab.key(key_event(KeyCode::Enter));

    assert_eq!(tab.ask.as_ref().map(|(ask, _)| ask), Some(&what));
    assert!(
        tab.error.as_deref().is_some_and(|error| error.starts_with("save: ")),
        "{:?}",
        tab.error
    );
}

#[test]
fn a_renamed_sequence_keeps_the_list_cursor() {
    let _g = crate::engine::ENV_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let (mut tab, _) = opened("rename-cursor", TWO);

    tab.ask = Some((Ask::RenameSequence, input(true, "name", "Zz last")));
    tab.key(key_event(KeyCode::Enter));
    let row = tab.list()[tab.at];

    assert_eq!(tab.lib.sequences[row].name, "Zz last");
}

#[test]
fn a_move_never_replaces_the_other_layers_file() {
    let _g = crate::engine::ENV_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let (mut tab, file) = opened("layer", TWO);
    let user = sequences::user_dir(sequences::SEQUENCES);

    std::fs::create_dir_all(&user).unwrap();
    std::fs::write(user.join("two.toml"), "name = \"Mine\"\n").unwrap();
    tab.move_layer();
    let kept = std::fs::read_to_string(user.join("two.toml")).unwrap();

    std::fs::remove_file(user.join("two.toml")).unwrap();

    assert_eq!(kept, "name = \"Mine\"\n");
    assert!(file.exists());
    assert!(
        tab.error
            .as_deref()
            .is_some_and(|error| error.contains("two.toml already"))
    );
}

#[test]
fn shift_l_on_an_empty_rail_does_nothing() {
    let _g = crate::engine::ENV_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let (mut tab, _) = opened("empty", "name = \"Two\"\n");

    tab.picker = None;
    tab.key(KeyEvent::new(KeyCode::Char('L'), KeyModifiers::SHIFT));

    assert_eq!(tab.target, None);
}

#[test]
fn ctrl_f_keeps_what_the_editor_holds() {
    crate::engine::sequences::fixtures::install();
    let _g = crate::engine::ENV_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let (mut tab, _) = opened("fork", "name = \"Two\"\n[[step]]\nuse = \"implement\"\n");

    tab.key(key_event(KeyCode::Enter));
    typed(&mut tab, " ZZ");
    tab.key(ctrl('f'));
    tab.key(ctrl('s'));

    assert!(
        saved(&tab).steps[0]
            .text
            .as_deref()
            .is_some_and(|text| text.ends_with(" ZZ"))
    );
    assert!(!Library::load(None).step("implement").unwrap().text.ends_with(" ZZ"));
}

#[test]
fn a_click_on_another_sequence_ends_the_open_question() {
    let _g = crate::engine::ENV_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let (mut tab, _) = opened("click", TWO);
    let mut terminal = Terminal::new(TestBackend::new(110, 30)).unwrap();

    terminal.draw(|frame| tab.draw(frame, frame.area(), true)).unwrap();
    tab.ask = Some((Ask::Promote(1), input(true, "step name", "x")));
    let row = tab.hit_regions.rows[0].0;

    tab.mouse(MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column: row.x,
        row: row.y,
        modifiers: KeyModifiers::NONE,
    });

    assert_eq!(tab.ask.map(|(ask, _)| ask), None);
}
