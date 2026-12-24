use std::path::PathBuf;

use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use super::*;

fn repo(name: &str) -> PathBuf {
    let repo = std::env::temp_dir().join(format!("ch-trackers-tab-{name}-{}", crate::engine::new_id()));

    std::fs::create_dir_all(&repo).unwrap();
    repo
}

fn press(tab: &mut TrackersTab, code: KeyCode) -> bool {
    tab.key(KeyEvent::new(code, KeyModifiers::NONE))
}

fn typed(tab: &mut TrackersTab, text: &str) {
    for char in text.chars() {
        press(tab, KeyCode::Char(char));
    }
}

fn file(repo: &std::path::Path) -> String {
    std::fs::read_to_string(crate::infra::trackers::config_path(repo)).unwrap_or_default()
}

fn drawn(tab: &mut TrackersTab) -> String {
    let mut terminal = Terminal::new(TestBackend::new(90, 14)).unwrap();

    terminal.draw(|frame| tab.draw(frame, frame.area(), true)).unwrap();

    let buffer = terminal.backend().buffer();

    (0..buffer.area.height)
        .map(|y| {
            (0..buffer.area.width)
                .map(|x| buffer[(x, y)].symbol())
                .collect::<String>()
        })
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn the_kind_row_writes_and_removes_the_tracker_file() {
    let repo = repo("kind");
    let mut tab = TrackersTab::new();

    tab.set_repo(Some(&repo));
    press(&mut tab, KeyCode::Enter);

    assert_eq!(Config::load(&repo).map(|config| config.kind), Some(Kind::Github));
    assert_eq!(tab.rows().len(), 5);

    press(&mut tab, KeyCode::Left);

    assert!(!crate::infra::trackers::configured(&repo));
    assert_eq!(tab.rows(), vec![Row::Kind]);
}

#[test]
fn linear_rows_save_team_states_and_status_keeping_other_keys() {
    let repo = repo("linear");
    let path = crate::infra::trackers::config_path(&repo);

    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, "# mine\n[tracker]\nkind = \"linear\"\n").unwrap();

    let mut tab = TrackersTab::new();

    tab.set_repo(Some(&repo));
    press(&mut tab, KeyCode::Down);
    press(&mut tab, KeyCode::Enter);
    press(&mut tab, KeyCode::Down);
    press(&mut tab, KeyCode::Enter);
    typed(&mut tab, "ENG");
    press(&mut tab, KeyCode::Enter);
    press(&mut tab, KeyCode::Down);
    press(&mut tab, KeyCode::Down);
    press(&mut tab, KeyCode::Enter);
    typed(&mut tab, "Reviewing");
    press(&mut tab, KeyCode::Enter);

    let config = Config::load(&repo).unwrap();

    assert!(file(&repo).starts_with("# mine"));
    assert!(!config.status);
    assert_eq!(config.team, "ENG");
    assert_eq!(config.states().review, "Reviewing");
    assert_eq!(config.states().started, "In Progress");
}

#[test]
fn esc_puts_the_text_back_and_writes_nothing() {
    let repo = repo("esc");
    let mut tab = TrackersTab::new();

    tab.set_repo(Some(&repo));
    press(&mut tab, KeyCode::Enter);
    press(&mut tab, KeyCode::Down);
    press(&mut tab, KeyCode::Down);
    press(&mut tab, KeyCode::Enter);
    typed(&mut tab, "wip");
    press(&mut tab, KeyCode::Esc);

    assert_eq!(tab.texts[1].text(), "");
    assert!(!file(&repo).contains("wip"));
}

#[test]
fn the_linear_key_shows_masked_and_never_reaches_the_file() {
    let repo = repo("key");
    let mut tab = TrackersTab::new();

    tab.set_repo(Some(&repo));
    press(&mut tab, KeyCode::Right);
    press(&mut tab, KeyCode::Right);
    press(&mut tab, KeyCode::Right);
    tab.cursor = tab.rows().len() - 1;
    press(&mut tab, KeyCode::Enter);
    typed(&mut tab, "lin_api_x");

    let screen = drawn(&mut tab);

    assert!(screen.contains("•••••••••"));
    assert!(!screen.contains("lin_api_x"));

    press(&mut tab, KeyCode::Enter);

    assert_eq!(tab.secret, "");
    assert_eq!(tab.note, "keychain: 0 calls in tests");
    assert!(!file(&repo).contains("lin_api"));
}

#[test]
fn up_from_the_first_row_leaves_and_the_rows_draw() {
    let repo = repo("draw");
    let mut tab = TrackersTab::new();

    tab.set_repo(Some(&repo));
    press(&mut tab, KeyCode::Enter);

    let screen = drawn(&mut tab);

    assert!(!press(&mut tab, KeyCode::Up));
    assert!(screen.contains("kind           GitHub"));
    assert!(screen.contains("review label"));
    assert!(screen.contains("GitHub saved: .codehead/tracker.toml"));
}

/// `none` on the way through the kinds: the owner's other keys and comments come back with the next kind.
#[test]
fn a_step_over_none_keeps_the_owners_other_keys() {
    let repo = repo("over-none");
    let path = crate::infra::trackers::config_path(&repo);

    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, "# ours\nextra = 1\n[tracker]\nkind = \"github\"\n").unwrap();
    let mut tab = TrackersTab::new();

    tab.set_repo(Some(&repo));
    press(&mut tab, KeyCode::Left);

    assert!(!path.exists());

    press(&mut tab, KeyCode::Right);
    let text = file(&repo);

    assert!(text.contains("# ours") && text.contains("extra = 1"), "{text}");
}

/// A file with a typo stays as it is.
#[test]
fn a_broken_tracker_file_is_not_replaced() {
    let repo = repo("broken");
    let path = crate::infra::trackers::config_path(&repo);

    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, "[tracker\nkind").unwrap();
    let mut tab = TrackersTab::new();

    tab.set_repo(Some(&repo));
    press(&mut tab, KeyCode::Enter);

    assert_eq!(file(&repo), "[tracker\nkind");
    assert!(tab.error && tab.note.contains("tracker.toml"), "{}", tab.note);
}

/// Linear's `Done` is no GitHub label: a new kind starts with its own names.
#[test]
fn another_kind_drops_the_state_names() {
    let repo = repo("other-kind");
    let path = crate::infra::trackers::config_path(&repo);

    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(
        &path,
        "[tracker]\nkind = \"linear\"\nteam = \"ENG\"\n[tracker.states]\nstarted = \"In Progress\"\nreview = \"In Review\"\ndone = \"Done\"\n",
    )
    .unwrap();

    let mut tab = TrackersTab::new();

    tab.set_repo(Some(&repo));

    for _ in 0..KINDS.len() {
        press(&mut tab, KeyCode::Right);

        if tab.kind == Some(Kind::Github) {
            break;
        }
    }

    assert_eq!(tab.kind, Some(Kind::Github));
    assert!(!file(&repo).contains("Done"), "{}", file(&repo));
}

#[test]
fn a_half_typed_key_is_gone_after_another_section() {
    let mut tab = TrackersTab::new();

    tab.secret = "lin_ha".into();
    tab.editing = true;

    assert!(tab.holds_esc());

    tab.enter();

    assert_eq!((tab.secret.as_str(), tab.holds_esc()), ("", false));
}
