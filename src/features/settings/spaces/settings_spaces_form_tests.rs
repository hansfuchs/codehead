use ratatui::crossterm::event::{KeyCode, KeyModifiers, MouseButton, MouseEventKind};

use super::tests::{codex_account, dir, drawn, press, presses, typed};
use super::*;

/// The form of `+ new space` in a dir with 1 space, open, named NAME.
fn form_named(test: &str, name: &str) -> (PathBuf, SpacesTab) {
    let spaces = dir(test, &[("work", "name = \"work\"\n")]);
    let mut tab = SpacesTab::new(spaces.clone());

    tab.open(1);
    tab.enter();
    tab.key(press(KeyCode::Enter));
    typed(&mut tab, name);
    tab.key(press(KeyCode::Enter));

    (spaces, tab)
}

#[test]
fn the_form_previews_the_space_and_save_writes_its_file() {
    let (spaces, mut tab) = form_named("form-save", "Side Gig");

    let rows = drawn(&mut tab, 110, 30).join("\n");

    assert!(rows.contains("new space") && rows.contains("Side Gig"), "{rows}");
    assert!(rows.contains("hides from") && rows.contains("work") && rows.contains("0 subscription · agents ask"));
    assert!(rows.contains("folders  0"), "{rows}");
    assert!(rows.contains(" save    cancel"), "{rows}");
    assert!(
        !tab.help(false).contains(&("enter", "save")),
        "enter: save shows only on save"
    );

    // name, + add folder, user, owners, ssh key, git identity, 2 sign-ins, home, sandbox
    presses(&mut tab, KeyCode::Down, 10);

    assert_eq!(tab.help(false), &[("↑↓", "row"), ("enter", "save"), ("esc", "cancel")]);

    tab.key(press(KeyCode::Enter));

    let text = std::fs::read_to_string(spaces.join("side-gig.toml")).unwrap();

    assert!(text.contains("name = \"Side Gig\""), "{text}");
    assert!(tab.form.is_none());
    assert_eq!(tab.spaces[tab.open].id, "side-gig", "its page opens");
}

#[test]
fn cancel_writes_0_file_and_drops_the_forms_sign_ins() {
    let (spaces, mut tab) = form_named("form-cancel", "formgone");

    presses(&mut tab, KeyCode::Down, 7);
    tab.key(press(KeyCode::Enter));

    let sign_in = tab.take_sign_in().unwrap();

    assert_eq!(
        (sign_in.provider.as_str(), sign_in.name.as_str()),
        ("codex", "formgone")
    );

    let account = codex_account("formgone");

    tab.sign_in_ended("codex", "formgone", None);

    let rows = drawn(&mut tab, 110, 30).join("\n");

    assert!(rows.contains("codex@formgone"), "the preview runs on it:\n{rows}");

    tab.key(press(KeyCode::Esc));

    assert!(tab.form.is_none());
    assert!(!spaces.join("formgone.toml").exists());
    assert!(!account.exists(), "the form's sign-in dropped");
}

#[test]
fn a_form_for_a_folder_has_it_checked() {
    let spaces = dir("form-folder", &[]);
    let folder = crate::infra::fixture::temp_dir("spaces-form-folder-repo");

    let form = SpaceForm::new_with_folder(&spaces, Some(&folder));

    let root = crate::infra::paths::tilde(folder.canonicalize().unwrap());

    assert_eq!(form.editor.space.roots, [root]);
}

/// A subscription of 0 space: its own row, enter adds it, the save writes it.
#[test]
fn enter_on_a_subscription_of_0_space_adds_it_to_the_new_space() {
    let (spaces, mut tab) = form_named("form-free", "spare");

    if let Some(form) = tab.form.as_mut() {
        form.editor.free = vec!["claude@spare".into()];
    }

    // name, + add folder, user, owners, ssh key, git identity: the free subscription
    presses(&mut tab, KeyCode::Down, 6);
    let help = tab.help(false).to_vec();
    let listed = drawn(&mut tab, 110, 30).join("\n");

    tab.key(press(KeyCode::Enter));
    let added = drawn(&mut tab, 110, 30).join("\n");

    // claude@spare, + Claude Code, + Codex, home, sandbox: save
    presses(&mut tab, KeyCode::Down, 5);
    tab.key(press(KeyCode::Enter));
    let text = std::fs::read_to_string(spaces.join("spare.toml")).unwrap();

    assert!(help.contains(&("enter", "add to space")), "{help:?}");
    assert!(listed.contains("+ claude@spare  in 0 space"), "{listed}");
    assert!(!listed.contains('›'), "0 chevron: {listed}");
    assert!(!added.contains("+ claude@spare"), "{added}");
    assert!(added.contains("claude@spare"), "the table and the preview: {added}");
    assert!(text.contains("subscriptions = [\"claude@spare\"]"), "{text}");
}

#[test]
fn a_click_on_another_row_applies_the_open_input() {
    let dir = std::env::temp_dir().join(format!("codehead-space-click-{}", std::process::id()));
    let mut form = SpaceForm::new(&dir);
    let mut terminal = ratatui::Terminal::new(ratatui::backend::TestBackend::new(100, 30)).unwrap();

    terminal.draw(|frame| form.draw(frame, frame.area(), true)).unwrap();
    let click = |column: u16, row: u16| MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column,
        row,
        modifiers: KeyModifiers::NONE,
    };
    let (name, folders) = (form.editor.hits[0].0, form.editor.hits[1].0);

    form.mouse(click(name.x, name.y));
    form.paste("work");
    form.mouse(click(folders.x, folders.y));

    assert_eq!(form.editor.space.name, "work", "the click keeps the typed name");
}

#[test]
fn a_click_on_a_sign_in_saves_the_open_name_first() {
    let spaces = dir("click-sign-in", &[("work", "name = \"work\"\n")]);
    let mut tab = SpacesTab::new(spaces.clone());

    let click = |tab: &mut SpacesTab, index: usize| {
        let _ = drawn(tab, 120, 30);
        let hit = tab.page.as_ref().unwrap().hits[index].0;

        tab.mouse(MouseEvent {
            kind: MouseEventKind::Down(MouseButton::Left),
            column: hit.x,
            row: hit.y,
            modifiers: KeyModifiers::NONE,
        });
    };

    click(&mut tab, 0);
    typed(&mut tab, "Z");

    // name, + add folder, user, owners, ssh key, git identity, + Claude Code
    click(&mut tab, 6);

    let saved = std::fs::read_to_string(spaces.join("work.toml")).unwrap_or_default();

    assert!(saved.contains('Z'), "{saved}");
    assert_eq!(tab.take_sign_in().unwrap().provider, "claude");
}

/// Tab around the regions, ctrl+r and a reload keep what the form holds; another space drops it.
#[test]
fn a_half_filled_form_stays_until_another_space_opens() {
    let dir = dir("form-stays", &[("work", "name = \"work\"\n")]);
    let mut tab = SpacesTab::new(dir);

    tab.open(1);
    tab.enter();
    tab.key(press(KeyCode::Enter));
    typed(&mut tab, "lab");
    tab.enter();
    tab.reload();
    tab.open(1);

    assert!(drawn(&mut tab, 100, 24).join("\n").contains("lab"));

    tab.open(0);

    assert!(tab.form.is_none());
}
