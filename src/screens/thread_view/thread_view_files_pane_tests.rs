use super::*;

#[test]
fn merge_is_the_3rd_view_its_keys_its_context() {
    let (tx, _rx) = crate::infra::bus::channel();
    let mut view = View::new("mergetest-0000", Path::new("/tmp"), "t", tx);

    view.key(KeyEvent::new(KeyCode::Char('4'), KeyModifiers::ALT));

    assert_eq!(view.panes.pane, Pane::Merge);

    view.merge_state.merge.detail = crate::screens::merge::tests::with(crate::screens::merge::tests::pr());

    // letters: the tab's keys (0 prompt text, i too); shift+tab: the prompt
    view.key(KeyEvent::new(KeyCode::Char('k'), KeyModifiers::NONE));
    view.key(KeyEvent::new(KeyCode::Char('i'), KeyModifiers::NONE));

    assert_eq!(view.prompt.input.text(), "");
    assert!(!view.panes.prompt_focus);

    view.key(KeyEvent::new(KeyCode::BackTab, KeyModifiers::SHIFT));

    assert!(view.panes.prompt_focus);

    for character in "fix the lint".chars() {
        view.key(KeyEvent::new(KeyCode::Char(character), KeyModifiers::NONE));
    }

    view.key(KeyEvent::new(KeyCode::Enter, KeyModifiers::CONTROL));
    let sent = view.prompt.pending.last().map_or_default(|(text, ..)| text.clone());

    assert!(
        sent.starts_with("fix the lint")
            && sent.contains("[codehead: context from the merge tab]")
            && sent.contains("CI / lint"),
        "{sent}"
    );
}

#[test]
fn the_files_filter_takes_every_letter_and_esc() {
    let (tx, _rx) = crate::infra::bus::channel();
    let mut view = View::new("filesfilter-0000", Path::new("/tmp"), "t", tx);

    view.key(KeyEvent::new(KeyCode::Char('5'), KeyModifiers::ALT));

    assert_eq!(view.panes.pane, Pane::Files);

    view.key(KeyEvent::new(KeyCode::Char('f'), KeyModifiers::CONTROL));

    for character in "ix".chars() {
        view.key(KeyEvent::new(KeyCode::Char(character), KeyModifiers::NONE));
    }

    // `i` went to the filter, not to the prompt focus
    assert!(view.panes.files.typing() && !view.panes.prompt_focus && view.prompt.input.text().is_empty());

    view.key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));
    view.key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));

    assert!(
        !view.panes.files.typing() && view.keys.last_esc.is_none(),
        "esc: the filter only"
    );
}

#[test]
fn files_is_the_4th_view_with_its_keys() {
    let (tx, _rx) = crate::infra::bus::channel();
    let mut view = View::new("filestest-0000", Path::new("/tmp"), "t", tx);

    view.key(KeyEvent::new(KeyCode::Char('5'), KeyModifiers::ALT));

    assert_eq!(view.panes.pane, Pane::Files);

    // letters: view keys, 0 prompt text
    view.key(KeyEvent::new(KeyCode::Char('j'), KeyModifiers::NONE));

    assert_eq!(view.prompt.input.text(), "");

    // the menu: yazi on the worktree, for the view loop
    view.menu_action(crate::screens::quick_menu::Action::Command(14));

    assert_eq!(view.panes.yazi.as_deref(), Some(Path::new("/tmp")));

    // a pick: its path into the prompt, relative to the worktree
    view.yazi_picked(&["/tmp/src/a.rs".to_string()]);

    assert_eq!(view.prompt.input.text(), "src/a.rs ");

    // alt+1 from files: back to chat
    view.key(KeyEvent::new(KeyCode::Char('1'), KeyModifiers::ALT));

    assert_eq!(view.panes.pane, Pane::Code);
}

/// enter on a file of the files tab: its path into the prompt, relative to the worktree.
#[test]
fn a_file_path_goes_into_the_prompt() {
    let (tx, _rx) = crate::infra::bus::channel();
    let mut view = View::new("filesprompt-0000", Path::new("/tmp"), "t", tx);

    view.prompt.input.insert("look at ");
    view.files_act(crate::features::files::Act::Prompt("/tmp/src/a.rs".into()));

    assert_eq!(view.prompt.input.text(), "look at src/a.rs ");
}

/// e / enter on a web page of the files tab: the browser, its link as is into the prompt.
#[test]
fn a_web_page_opens_in_the_browser_and_its_link_goes_into_the_prompt() {
    let (tx, _rx) = crate::infra::bus::channel();
    let mut view = View::new("filesweb-0000", Path::new("/tmp"), "t", tx);
    let url = "https://claude.ai/artifact/abcdefgh";

    view.prompt.input.insert("look at ");
    view.files_act(crate::features::files::Act::Browse(url.into()));

    assert_eq!(view.prompt.input.text(), "look at ");

    view.files_act(crate::features::files::Act::Prompt(url.into()));

    assert_eq!(view.prompt.input.text(), format!("look at {url} "));
}
