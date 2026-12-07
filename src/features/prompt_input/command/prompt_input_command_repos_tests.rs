use super::*;

const HERE: &str = "/r/codehead";
const PLATFORM: &str = "/r/platform";

fn thread(title: &str, group: &str, time: u64) -> Item {
    Item {
        label: title.into(),
        detail: "main · 2h".into(),
        insert: title.into(),
        time,
        group: group.into(),
        id: format!("id-{title}"),
        ..Default::default()
    }
}

fn threads_of_3_places() -> Vec<Item> {
    vec![
        thread("old notes", "", 1),
        thread("menu keys", HERE, 2),
        thread("tabs", HERE, 3),
        thread("login fix", PLATFORM, 9),
    ]
}

/// `see >` with `mention` → `threads` open on ITEMS (the read is done), this repo: HERE.
fn repo_menu(items: Vec<Item>) -> (TextArea, Command) {
    let mut input = TextArea::new(false, "");
    let mut command = Command::default();

    input.set_text("see >");
    input.move_end();
    super::open_test_repos(&input, &mut command, items, HERE);

    (input, command)
}

fn drawn(command: &mut Command, input: &mut TextArea) -> String {
    screen(command, input, 120, 30, Rect::new(0, 26, 120, 4))
}

/// The drawn line that holds TEXT.
fn line_of<'screen>(area: &'screen str, text: &str) -> &'screen str {
    area.lines().find(|line| line.contains(text)).unwrap_or_default()
}

#[test]
fn threads_open_a_repo_menu_all_repos_on_top_this_repo_current_at_the_bottom() {
    let (mut input, mut command) = repo_menu(threads_of_3_places());

    let area = drawn(&mut command, &mut input);

    let order: Vec<usize> = ["all repos", "outside git", "platform", "codehead"]
        .iter()
        .map(|name| {
            area.find(&format!(" {name} "))
                .unwrap_or_else(|| panic!("{name}: {area}"))
        })
        .collect();

    assert!(order.is_sorted(), "{area}");
    assert!(line_of(&area, " codehead ").contains("this repo · 2"), "{area}");
    assert!(line_of(&area, " all repos ").contains(" 4 · "), "{area}");
    assert!(area.contains("mention › threads"), "{area}");
    assert_eq!(command.cursor[2], 3);
}

#[test]
fn a_picked_repo_shows_only_its_threads_and_a_pick_inserts_the_id() {
    let (mut input, mut command) = repo_menu(threads_of_3_places());

    assert!(key(&mut command, &mut input, KeyCode::Up));
    assert!(key(&mut command, &mut input, KeyCode::Enter));
    assert_eq!(super::open_level(&input, &mut command), Some(3));

    let area = drawn(&mut command, &mut input);

    assert!(area.contains("threads › platform"), "{area}");
    assert!(area.contains("login fix"), "{area}");
    assert!(!area.contains("menu keys") && !area.contains("old notes"), "{area}");
    assert!(key(&mut command, &mut input, KeyCode::Enter));
    assert_eq!(input.text(), "see thread \"login fix\" (id id-login fix) ");
}

#[test]
fn back_from_the_threads_lands_on_the_picked_repo() {
    let (mut input, mut command) = repo_menu(threads_of_3_places());

    assert!(key(&mut command, &mut input, KeyCode::Up));
    assert!(key(&mut command, &mut input, KeyCode::Enter));
    assert!(key(&mut command, &mut input, KeyCode::Backspace));

    let area = drawn(&mut command, &mut input);

    assert_eq!(super::open_level(&input, &mut command), Some(2));
    assert_eq!(command.cursor[2], 2);
    assert!(area.contains(" outside git "), "{area}");
}

#[test]
fn typed_text_filters_the_repos_and_all_repos_names_each_repo() {
    let (mut input, mut command) = repo_menu(threads_of_3_places());

    assert_eq!(super::menu(Level::Repos, "plat", &command), [2]);
    assert_eq!(
        super::menu(Level::Repos, "o", &command).last(),
        Some(&1),
        "best match at the bottom"
    );

    input.insert("all");

    assert!(key(&mut command, &mut input, KeyCode::Enter));

    let area = drawn(&mut command, &mut input);

    assert_eq!(input.text(), "see >");
    assert!(area.contains("threads › all repos"), "{area}");
    assert!(line_of(&area, "login fix").contains("platform · main · 2h"), "{area}");
    assert!(line_of(&area, "tabs").contains("codehead · main · 2h"), "{area}");
}

#[test]
fn a_single_repo_skips_the_repo_menu() {
    let (mut input, mut command) = repo_menu(vec![thread("menu keys", HERE, 2), thread("tabs", HERE, 3)]);

    let area = drawn(&mut command, &mut input);

    assert_eq!(super::open_level(&input, &mut command), Some(2));
    assert_eq!(command.path.last(), Some(&Level::Items(Kind::Threads)));
    assert!(area.contains("mention › threads") && area.contains("tabs"), "{area}");
    assert!(!area.contains("this repo"), "{area}");
}

#[test]
fn deleted_threads_go_archived_ones_say_so() {
    let record = |id: &str, state: &str, updated: u64| crate::domain::threads::Thread {
        id: id.into(),
        title: format!("task {id}\nmore"),
        state: state.into(),
        updated,
        repo: Some(PLATFORM.into()),
        ..Default::default()
    };

    let items = super::sources::thread_items(vec![
        record("b", "archived", 2),
        record("c", "deleted", 3),
        record("a", "open", 1),
    ]);

    let rows: Vec<(&str, &str, &str)> = items
        .iter()
        .map(|item| (item.label.as_str(), item.group.as_str(), item.id.as_str()))
        .collect();

    assert_eq!(rows, [("task a", PLATFORM, "a"), ("task b", PLATFORM, "b")]);
    assert!(items[1].detail.starts_with("archived"), "{}", items[1].detail);
    assert!(!items[0].detail.contains("archived"), "{}", items[0].detail);
}
