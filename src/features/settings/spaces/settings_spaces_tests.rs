use std::path::{Path, PathBuf};

use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use super::*;
use crate::engine::accounts;
use crate::features::settings::settings_fixture_tests::{screen, settings};

/// A JWT of `a@acme.com` (`ChatGPT` user `user-a`, plan plus): a codex sign-in's `id_token`.
pub(super) const TOKEN: &str = "e30.eyJlbWFpbCI6ImFAYWNtZS5jb20iLCJodHRwczovL2FwaS5vcGVuYWkuY29tL2F1dGgiOnsiY2hhdGdwdF9wbGFuX3R5cGUiOiJwbHVzIiwiY2hhdGdwdF91c2VyX2lkIjoidXNlci1hIn19.sig";

/// A spaces dir of its own with FILES (id, text).
pub(super) fn dir(name: &str, files: &[(&str, &str)]) -> PathBuf {
    let dir = crate::infra::fixture::temp_dir(&format!("spaces-{name}")).join("spaces");

    std::fs::create_dir_all(&dir).unwrap();

    for (id, text) in files {
        std::fs::write(dir.join(format!("{id}.toml")), text).unwrap();
    }

    dir
}

pub(super) fn press(code: KeyCode) -> KeyEvent {
    KeyEvent::new(code, KeyModifiers::NONE)
}

/// CODE pressed COUNT times.
pub(super) fn presses(tab: &mut SpacesTab, code: KeyCode, count: usize) {
    for _ in 0..count {
        tab.key(press(code));
    }
}

/// TEXT typed into the open input, key by key.
pub(super) fn typed(tab: &mut SpacesTab, text: &str) {
    for letter in text.chars() {
        tab.key(press(KeyCode::Char(letter)));
    }
}

/// The rows of TAB drawn on a WIDTH x HEIGHT screen, with the keys.
pub(super) fn drawn(tab: &mut SpacesTab, width: u16, height: u16) -> Vec<String> {
    let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();

    terminal.draw(|frame| tab.draw(frame, frame.area(), true)).unwrap();

    let buffer = terminal.backend().buffer();

    (0..height)
        .map(|y| {
            let row: String = (0..width).map(|x| buffer[(x, y)].symbol()).collect();

            row.trim_end().to_string()
        })
        .collect()
}

/// A codex account NAME signed in as `a@acme.com`.
pub(super) fn codex_account(name: &str) -> PathBuf {
    let account = accounts::dir("codex", name);

    std::fs::create_dir_all(&account).unwrap();
    std::fs::write(
        account.join("auth.json"),
        format!("{{\"tokens\":{{\"id_token\":\"{TOKEN}\"}}}}"),
    )
    .unwrap();

    account
}

fn file_of(dir: &Path, id: &str) -> String {
    std::fs::read_to_string(dir.join(format!("{id}.toml"))).unwrap()
}

#[test]
fn the_rail_lists_each_space_in_its_color_then_new_space() {
    let (directory, mut settings) = settings("spaces-rail");
    let spaces = dir(
        "rail",
        &[
            ("work", "name = \"work\"\ncolor = \"sky\"\n"),
            ("personal", "name = \"personal\"\ncolor = \"mauve\"\n"),
        ],
    );

    settings.spaces = SpacesTab::new(spaces);
    settings.rail = true;
    settings.go(0);

    let rows = screen(&mut settings, 100, 30);

    assert!(rows[0].starts_with(" spaces"), "{rows:?}");
    assert!(rows[1].starts_with("  ▪ personal") && rows[2].starts_with("  ▪ work"));
    assert!(rows[3].starts_with("  + new space") && rows[4].starts_with(" codehead"));
    assert_eq!(
        settings.help(),
        &[("↑↓", "space"), ("enter", "open"), ("d d", "delete")]
    );

    let _ = std::fs::remove_dir_all(directory);
}

#[test]
fn without_spaces_the_page_says_why_and_how_to_make_one() {
    let mut tab = SpacesTab::new(dir("none", &[]));

    let rows = drawn(&mut tab, 70, 20).join("\n");

    assert!(rows.contains("0 spaces") && rows.contains("enter: new space"), "{rows}");
    assert!(!rows.contains("wall"));
}

#[test]
fn a_space_page_draws_its_rows_and_mutes_the_empty_ones() {
    let mut tab = SpacesTab::new(dir("page", &[("work", "name = \"work\"\ncolor = \"sky\"\n")]));

    let rows = drawn(&mut tab, 100, 30).join("\n");

    for text in [
        "name",
        "color",
        "+ add folder",
        "github user",
        "github owners",
        "none · owner check only",
        "git identity",
        "subscriptions",
        "+ Claude Code",
        "+ Codex",
        "agents",
        "none · default GitHub login",
        "none · folders only",
        "none · git config",
        "none · servers of 0 space only",
        "▪ sky  ▪ mauve  ▪ teal  ▪ peach",
        "mcp servers",
        "sandbox",
    ] {
        assert!(rows.contains(text), "{text} not in\n{rows}");
    }

    assert!(
        rows.starts_with("▪ work\n\nname"),
        "the head, a blank, the rows:\n{rows}"
    );
    assert!(rows.contains("name           work"), "0 focus mark:\n{rows}");
    assert!(!rows.contains('›'), "0 chevron:\n{rows}");
    assert!(!rows.contains("wall"));
}

#[test]
fn a_rename_keeps_the_id_and_writes_the_name_only() {
    let spaces = dir("rename", &[("work", "# mine\nname = \"work\"\ncolor = \"sky\"\n")]);
    let mut tab = SpacesTab::new(spaces.clone());

    tab.key(press(KeyCode::Enter));

    assert_eq!(tab.help(false), &[("enter", "apply"), ("esc", "undo edit")]);

    presses(&mut tab, KeyCode::Backspace, 4);
    typed(&mut tab, "Day Job");
    tab.key(press(KeyCode::Enter));

    let rows = drawn(&mut tab, 100, 30).join("\n");

    assert_eq!(
        file_of(&spaces, "work"),
        "# mine\nname = \"Day Job\"\ncolor = \"sky\"\n"
    );
    assert_eq!(
        (tab.spaces[0].id.as_str(), tab.spaces[0].name.as_str()),
        ("work", "Day Job")
    );
    assert!(rows.contains("saved · spaces/work.toml"), "{rows}");
}

#[test]
fn enter_on_add_folder_takes_a_path_and_writes_it() {
    let spaces = dir("folder", &[("work", "name = \"work\"\ncolor = \"sky\"\n")]);
    let folder = crate::infra::fixture::temp_dir("spaces-folder-repo");
    let mut tab = SpacesTab::new(spaces.clone());

    presses(&mut tab, KeyCode::Down, 2);

    assert_eq!(
        tab.help(false),
        &[("↑↓", "row"), ("enter", "add folder"), ("esc", "rail")]
    );

    tab.key(press(KeyCode::Enter));
    tab.paste(&folder.display().to_string());
    tab.key(press(KeyCode::Enter));

    let root = crate::infra::paths::tilde(folder.canonicalize().unwrap());

    assert_eq!(tab.spaces[0].roots, std::slice::from_ref(&root));
    assert!(file_of(&spaces, "work").contains(&format!("roots = [\"{root}\"]")));

    // d d on it: out again
    tab.key(press(KeyCode::Char('d')));
    tab.key(press(KeyCode::Char('d')));

    assert_eq!(tab.spaces[0].roots, Vec::<String>::new());
}

#[test]
fn a_failed_check_puts_the_file_back_and_says_why() {
    let spaces = dir(
        "check",
        &[
            (
                "work",
                "name = \"work\"\ncolor = \"sky\"\nsubscriptions = [\"codex@shared\"]\n",
            ),
            ("side", "name = \"side\"\ncolor = \"teal\"\n"),
        ],
    );
    let mut tab = SpacesTab::new(spaces.clone());
    let before = file_of(&spaces, "side");

    tab.open(0);
    tab.page
        .as_mut()
        .unwrap()
        .space
        .subscriptions
        .push("codex@shared".into());
    tab.write();

    let rows = drawn(&mut tab, 100, 30).join("\n");

    assert_eq!(file_of(&spaces, "side"), before);
    assert_eq!(tab.page.as_ref().unwrap().space.subscriptions, Vec::<String>::new());
    assert!(rows.contains("✕") && rows.contains("codex@shared"), "{rows}");
}

#[test]
fn delete_on_the_rail_refuses_a_space_with_threads_and_lists_them() {
    let spaces = dir(
        "delete",
        &[
            ("busy", "name = \"busy\"\ncolor = \"sky\"\n"),
            ("idle", "name = \"idle\"\ncolor = \"teal\"\n"),
        ],
    );
    let mut thread = crate::engine::store::Thread::new("fix the login", "task", &spaces, Vec::new());

    thread.space = Some("busy".into());
    thread.save().unwrap();

    let mut tab = SpacesTab::new(spaces.clone());

    tab.rail_key(press(KeyCode::Char('d')));

    assert_eq!(tab.rail_note, ["d again · delete busy"]);

    tab.rail_key(press(KeyCode::Char('d')));

    let rows = drawn(&mut tab, 100, 30).join("\n");

    assert!(
        rows.contains("✕ busy has 1 thread") && rows.contains("fix the login"),
        "{rows}"
    );
    assert!(
        rows.ends_with("✕ busy has 1 thread\n  fix the login"),
        "the last rows:\n{rows}"
    );
    assert!(spaces.join("busy.toml").exists());

    tab.open(1);
    tab.rail_key(press(KeyCode::Char('d')));
    tab.rail_key(press(KeyCode::Char('d')));

    assert!(!spaces.join("idle.toml").exists());
    assert_eq!(tab.rail_note, ["deleted · spaces/idle.toml"]);
}

#[test]
fn plus_claude_code_suspends_for_a_sign_in_named_for_the_space() {
    let spaces = dir("claude", &[("signon", "name = \"signon\"\ncolor = \"sky\"\n")]);
    let mut tab = SpacesTab::new(spaces.clone());

    // name, color, + add folder, user, owners, ssh key, git identity, + Claude Code
    presses(&mut tab, KeyCode::Down, 7);

    assert_eq!(tab.help(false), &[("↑↓", "row"), ("enter", "sign in"), ("esc", "rail")]);

    tab.key(press(KeyCode::Enter));

    let sign_in = tab.take_sign_in().unwrap();

    assert_eq!((sign_in.provider.as_str(), sign_in.name.as_str()), ("claude", "signon"));
    assert!(tab.take_sign_in().is_none(), "1 suspend per sign-in");

    // the command failed: 0 key, the hint in the last row
    tab.sign_in_ended("claude", "signon", Some("`claude setup-token` ended with 1".into()));

    let rows = drawn(&mut tab, 120, 30).join("\n");

    assert!(
        rows.contains("✕ claude@signon · `claude setup-token` ended with 1"),
        "{rows}"
    );
    assert!(!file_of(&spaces, "signon").contains("subscriptions"));
}

#[test]
fn a_new_subscription_takes_the_next_free_name() {
    let spaces = dir(
        "collision",
        &[
            ("taken", "name = \"taken\"\ncolor = \"sky\"\n"),
            (
                "other",
                "name = \"other\"\ncolor = \"teal\"\nsubscriptions = [\"claude@taken\"]\n",
            ),
        ],
    );
    let mut tab = SpacesTab::new(spaces);

    tab.open(1);
    presses(&mut tab, KeyCode::Down, 7);
    tab.key(press(KeyCode::Enter));

    assert_eq!(tab.take_sign_in().unwrap().name, "taken-2");
}

#[test]
fn a_codex_sign_in_adds_its_key_with_its_login() {
    let spaces = dir("codex", &[("codexok", "name = \"codexok\"\ncolor = \"sky\"\n")]);
    let mut tab = SpacesTab::new(spaces.clone());

    presses(&mut tab, KeyCode::Down, 8);
    tab.key(press(KeyCode::Enter));

    let sign_in = tab.take_sign_in().unwrap();

    assert_eq!((sign_in.provider.as_str(), sign_in.name.as_str()), ("codex", "codexok"));

    codex_account("codexok");
    tab.sign_in_ended("codex", "codexok", None);

    // the other tests list the accounts: this one gone at once
    accounts::drop_account("codex", "codexok");

    let rows = drawn(&mut tab, 120, 30).join("\n");

    assert!(file_of(&spaces, "codexok").contains("subscriptions = [\"codex@codexok\"]"));
    assert!(rows.contains("a@acme.com") && rows.contains("Plus"), "{rows}");
}

#[test]
fn a_login_another_space_holds_is_dropped_with_a_note() {
    let spaces = dir(
        "duplicate",
        &[
            ("dupnew", "name = \"dupnew\"\ncolor = \"sky\"\n"),
            (
                "dupold",
                "name = \"dupold\"\ncolor = \"teal\"\nsubscriptions = [\"codex@dupold\"]\n",
            ),
        ],
    );

    codex_account("dupold");

    let mut tab = SpacesTab::new(spaces.clone());

    presses(&mut tab, KeyCode::Down, 8);
    tab.key(press(KeyCode::Enter));
    tab.take_sign_in().unwrap();

    let account = codex_account("dupnew");

    tab.sign_in_ended("codex", "dupnew", None);
    accounts::drop_account("codex", "dupold");

    let rows = drawn(&mut tab, 120, 30).join("\n");

    assert!(
        rows.contains("✕ a@acme.com is in dupold already · sign-in dropped"),
        "{rows}"
    );
    assert!(!account.exists());
    assert!(!file_of(&spaces, "dupnew").contains("subscriptions"));
}

/// The fg of the 1st cell of TEXT on TAB drawn 120 x 30.
fn fg_of(tab: &mut SpacesTab, text: &str) -> ratatui::style::Color {
    let mut terminal = Terminal::new(TestBackend::new(120, 30)).unwrap();

    terminal.draw(|frame| tab.draw(frame, frame.area(), true)).unwrap();

    let buffer = terminal.backend().buffer();
    let row = drawn(tab, 120, 30).iter().position(|row| row.contains(text)).unwrap();
    let line = &drawn(tab, 120, 30)[row];
    let column = line[..line.find(text).unwrap()].chars().count();

    buffer[(column as u16, row as u16)].fg
}

#[test]
fn a_subscription_row_colors_its_state_only() {
    let spaces = dir(
        "states",
        &[(
            "states",
            "name = \"states\"\ncolor = \"sky\"\nsubscriptions = [\"codex@stateok\", \"codex@stategone\"]\n",
        )],
    );

    codex_account("stateok");
    let mut tab = SpacesTab::new(spaces);

    accounts::drop_account("codex", "stateok");

    let palette = crate::ui::theme::pal();

    assert_eq!(fg_of(&mut tab, "signed in"), palette.success());
    assert_eq!(fg_of(&mut tab, "0 login"), palette.error());
    assert_eq!(fg_of(&mut tab, "codex@stateok"), palette.text);
}

#[test]
fn enter_on_new_space_gives_the_form_the_keys_its_name_row_marked_and_a_preview_at_100_columns() {
    let buffer = new_space_form(100, 30);
    let rows: Vec<String> = (0..30)
        .map(|y| (0..100).map(|x| buffer[(x, y)].symbol()).collect())
        .collect();
    let name = rows
        .iter()
        .find(|row| row.contains("name"))
        .cloned()
        .unwrap_or_default();

    let at = rows.iter().position(|row| row.contains("name")).unwrap_or_default();
    let column = rows[at].find("name").unwrap_or_default();

    assert!(name.contains("name           ops"), "0 focus mark: {name}");
    assert_eq!(
        buffer[(
            u16::try_from(column).unwrap_or_default(),
            u16::try_from(at).unwrap_or_default()
        )]
            .bg,
        crate::ui::theme::pal().surface1,
        "the name row on the focus bg"
    );
    assert!(name.contains("preview"), "the preview fits 100 columns: {name}");
}

/// SETTINGS drawn on a WIDTH x HEIGHT screen: its cells, with their colors.
fn buffer(settings: &mut crate::features::settings::Settings, width: u16, height: u16) -> ratatui::buffer::Buffer {
    let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();

    terminal.draw(|frame| settings.draw(frame, frame.area(), true)).unwrap();
    terminal.backend().buffer().clone()
}

/// The dump's page `work`: claude@work signed in as `a@example.com`, claude@old expired.
pub(crate) fn work_page(width: u16, height: u16) -> ratatui::buffer::Buffer {
    let (_, mut settings) = settings("spaces-dump-page");
    let home = crate::engine::data_dir().join("spaces").join("work").join("claude");

    std::fs::create_dir_all(&home).unwrap();
    std::fs::write(
        home.join(".claude.json"),
        r#"{"oauthAccount":{"emailAddress":"a@example.com","organizationType":"claude_max"}}"#,
    )
    .unwrap();

    for name in ["work", "old"] {
        std::fs::create_dir_all(accounts::dir("claude", name)).unwrap();
    }

    std::fs::write(crate::engine::data_dir().join("login-minted-claude@old"), "1").unwrap();
    settings.spaces = SpacesTab::new(dir(
        "dump-page",
        &[(
            "work",
            "name = \"work\"\ncolor = \"sky\"\nroots = [\"~/projects/acme\"]\nsubscriptions = [\"claude@work\", \"claude@old\"]\n[github]\nowners = [\"acme\"]\n",
        )],
    ));
    settings.rail = true;
    settings.go(0);
    settings.key(press(KeyCode::Enter));

    buffer(&mut settings, width, height)
}

/// The dump's form of `+ new space`, reached as the app does (enter on the rail): `ops` typed
/// into its name row, the keys still on it.
pub(crate) fn new_space_form(width: u16, height: u16) -> ratatui::buffer::Buffer {
    let (_, mut settings) = settings("spaces-dump-form");

    settings.spaces = SpacesTab::new(dir("dump-form", &[("work", "name = \"work\"\ncolor = \"sky\"\n")]));
    settings.rail = true;
    settings.go(0);
    settings.spaces.open(1);
    settings.key(press(KeyCode::Enter));
    settings.key(press(KeyCode::Enter));

    for letter in "ops".chars() {
        settings.key(press(KeyCode::Char(letter)));
    }

    settings.key(press(KeyCode::Enter));

    buffer(&mut settings, width, height)
}

/// The dump's rail after `d d` on work, which holds 1 thread: the refusal in its last rows.
pub(crate) fn delete_refused(width: u16, height: u16) -> ratatui::buffer::Buffer {
    let (_, mut settings) = settings("spaces-dump-delete");
    let spaces = dir("dump-delete", &[("work", "name = \"work\"\ncolor = \"sky\"\n")]);
    let mut thread = crate::engine::store::Thread::new("fix the deploy", "task", &spaces, Vec::new());

    thread.space = Some("work".into());
    thread.save().unwrap();
    settings.spaces = SpacesTab::new(spaces);
    settings.rail = true;
    settings.go(0);
    settings.key(press(KeyCode::Char('d')));
    settings.key(press(KeyCode::Char('d')));

    let drawn = buffer(&mut settings, width, height);

    let _ = crate::engine::store::delete(&thread.id);

    drawn
}
