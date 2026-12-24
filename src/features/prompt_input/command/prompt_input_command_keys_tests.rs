use super::*;
use ratatui::crossterm::event::KeyModifiers;

fn typed(text: &str) -> TextArea {
    let mut input = TextArea::new(false, "");

    input.set_text(text);
    input.move_end();
    input
}

fn item(insert: &str, id: &str) -> Item {
    Item {
        label: insert.into(),
        insert: insert.into(),
        id: id.into(),
        ..Default::default()
    }
}

fn items_menu(items: Vec<Item>) -> (TextArea, Command) {
    let input = typed(">");
    let mut command = Command::default();

    super::open_level(&input, &mut command);
    command.path = vec![Level::Kinds, Level::Items(Kind::Notes)];
    command.items = items;
    super::set_items(&mut command);
    command.settle("");

    (input, command)
}

#[test]
fn a_capital_letter_after_a_preview_goes_on_with_the_typed_text() {
    let (mut input, mut command) = items_menu(vec![item("alpha", ""), item("beta", "")]);

    assert!(command.key(KeyEvent::new(KeyCode::Up, KeyModifiers::NONE), &mut input));
    assert!(input.text().contains("alpha"), "{}", input.text());
    assert!(!command.key(KeyEvent::new(KeyCode::Char('B'), KeyModifiers::SHIFT), &mut input));

    assert_eq!(input.text(), ">");
}

#[test]
fn right_opens_a_level_and_never_runs_a_command() {
    let mut command = Command {
        can_branch: true,
        ..Default::default()
    };
    let mut input = typed(">");

    super::open_level(&input, &mut command);
    command.settle("");

    for row in 0..super::menu(Level::Commands, "", &command).len() {
        command.cursor[0] = row;
        command.key(KeyEvent::new(KeyCode::Right, KeyModifiers::NONE), &mut input);

        assert!(command.action.is_none(), "row {row}");
        assert_eq!(input.text(), ">", "row {row}");

        command.path.clear();
    }
}

#[test]
fn the_send_key_on_issue_opens_the_issues() {
    let mut command = Command {
        issues: true,
        ..Default::default()
    };
    let mut input = typed(">issue");

    super::open_level(&input, &mut command);

    assert!(command.key(KeyEvent::new(KeyCode::Enter, KeyModifiers::CONTROL), &mut input));
    assert!(command.action.is_some());
}

#[test]
fn fresh_items_keep_the_cursor_on_its_thread_among_equal_titles() {
    let (_, mut command) = items_menu(vec![item("fix", "a"), item("fix", "b"), item("fix", "c")]);

    command.cursor[2] = 1;
    command.update_items(vec![
        item("new", "d"),
        item("fix", "a"),
        item("fix", "b"),
        item("fix", "c"),
    ]);

    assert_eq!(command.items[command.matched.1[command.cursor[2]]].id, "b");
}

#[test]
fn a_failed_issue_read_is_no_empty_list() {
    let dir = std::env::temp_dir().join(format!("codehead-issues-none-{}", std::process::id()));

    std::fs::create_dir_all(&dir).unwrap();

    assert!(issues(&dir).is_none());

    std::fs::remove_dir_all(&dir).unwrap();
}
