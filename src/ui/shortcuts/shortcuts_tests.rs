use super::*;

fn shortcut(name: &str, text: &str) -> Shortcut {
    Shortcut {
        name: name.into(),
        text: text.into(),
    }
}

#[test]
fn names_expand_at_word_starts_only() {
    let list = vec![shortcut("review", "line 1\nline 2"), shortcut("fix", "fix it")];

    assert_eq!(expand_with(&list, "please #review now"), "please line 1\nline 2 now");
    assert_eq!(expand_with(&list, "#fix"), "fix it");

    // 0 shortcut, a # in a word, a longer name: as typed
    assert_eq!(expand_with(&list, "issue #12 a#fix #fixes"), "issue #12 a#fix #fixes");
    assert_eq!(matches(&list, "fi"), [1]);
    assert_eq!(matches(&list, "e"), [0]);
}

#[test]
fn the_file_round_trips_multiline_texts() {
    let list = vec![shortcut("a", "x\ny 'z'"), shortcut("b-2", "has ''' in it")];

    assert_eq!(parse(&render(&list)).unwrap(), list);
}

#[test]
fn the_dropdown_previews_the_name_and_tab_puts_the_text_in() {
    let _g = crate::engine::ENV_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);

    save(&[
        shortcut("review", "review it\nall"),
        shortcut("rebase", "rebase on main"),
    ])
    .unwrap();
    let mut pick = Pick::default();
    let mut input = TextArea::new(false, "");

    input.set_text("go #re");
    input.move_end();
    let press = |code| KeyEvent::new(code, KeyModifiers::NONE);

    // ↓: the 2nd row's name in the text at once; the typed query keeps both rows
    assert!(pick.key(press(KeyCode::Down), &mut input));
    assert_eq!(input.text(), "go #review");
    assert!(pick.key(press(KeyCode::Down), &mut input));
    assert_eq!(input.text(), "go #rebase");

    // a name char: the typed query again, the char after it
    assert!(!pick.key(press(KeyCode::Char('v')), &mut input));
    assert_eq!(input.text(), "go #re");

    input.insert("v");

    assert!(pick.key(press(KeyCode::Tab), &mut input));
    assert_eq!(input.text(), "go review it\nall");

    let _ = std::fs::remove_file(path());
}

#[test]
fn the_file_holds_only_changes_to_the_builtins() {
    let _g = crate::engine::ENV_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let mut list: Vec<Shortcut> = defaults()
        .into_iter()
        .filter(|shortcut| shortcut.name != "perf")
        .collect();

    list.retain(|shortcut| shortcut.name != "review");
    list.push(shortcut("review", "my review"));
    save(&list).unwrap();
    let file = std::fs::read_to_string(path()).unwrap();

    // the edit and the hidden built-in in the file, the untouched built-ins not
    assert!(file.contains("my review") && file.contains("perf = ''"), "{file}");
    assert!(!file.contains("security"), "{file}");
    assert_eq!(get("review").as_deref(), Some("my review"));
    assert_eq!(get("perf"), None);
    assert!(get("security").is_some());

    let _ = std::fs::remove_file(path());
}

/// A file with a typo is the owner's text: a save keeps it and says why.
#[test]
fn a_save_never_replaces_a_broken_file() {
    let _g = crate::engine::ENV_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let file = crate::domain::shortcuts::path();

    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(&file, "mine = 'long text\n").unwrap();

    let refused = save(&[shortcut("new", "x")]).unwrap_err();

    assert!(refused.contains("shortcuts.toml"), "{refused}");
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "mine = 'long text\n");

    std::fs::remove_file(&file).unwrap();
}

fn press(tab: &mut Tab, code: KeyCode, modifiers: KeyModifiers) {
    tab.key(KeyEvent::new(code, modifiers));
}

/// Another window's shortcut stays, a rename is saved from the name field.
#[test]
fn a_save_changes_1_shortcut_of_the_file() {
    let _held = crate::engine::ENV_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);

    save(&[shortcut("one", "1"), shortcut("two", "2")]).unwrap();
    let mut tab = Tab::new();

    save(&[shortcut("one", "1"), shortcut("two", "2"), shortcut("three", "3")]).unwrap();
    press(&mut tab, KeyCode::Char('R'), KeyModifiers::NONE);
    press(&mut tab, KeyCode::Char('x'), KeyModifiers::NONE);
    press(&mut tab, KeyCode::Char('s'), KeyModifiers::CONTROL);

    let names = || {
        all()
            .into_iter()
            .map(|shortcut| shortcut.name)
            .collect::<std::collections::BTreeSet<_>>()
    };

    assert_eq!(tab.focus, Focus::List);
    assert_eq!(names(), ["onex", "three", "two"].map(String::from).into());

    save(&[shortcut("onex", "1"), shortcut("two", "2"), shortcut("four", "4")]).unwrap();
    tab.at = tab.list.iter().position(|shortcut| shortcut.name == "two").unwrap();
    tab.delete();

    assert_eq!(names(), ["four", "onex"].map(String::from).into());
}

#[test]
fn a_new_hash_at_the_place_of_a_closed_one_opens() {
    let _held = crate::engine::ENV_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);

    save(&[shortcut("review", "review it")]).unwrap();
    let mut pick = Pick::default();
    let mut input = TextArea::new(false, "");

    input.set_text("#");
    input.move_end();

    assert!(pick.is_open(&input));

    pick.key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE), &mut input);

    assert!(!pick.is_open(&input));

    input.set_text("");

    assert!(!pick.is_open(&input));

    input.set_text("#");
    input.move_end();

    assert!(pick.is_open(&input));
}
