use super::*;

use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind};

use crate::domain::sandbox_access::Rule;

fn panel() -> Panel {
    let defaults = Access {
        template: Some(Template::Open),
        rules: vec![Rule {
            path: PathBuf::from("/srv/data"),
            level: Level::Read,
        }],
    };

    Panel::with(
        "fix sandboxes",
        defaults,
        Access::default(),
        vec![PathBuf::from("/code/app")],
        vec![PathBuf::from("/code/site"), PathBuf::from("/code/app")],
    )
}

fn press(panel: &mut Panel, code: KeyCode) -> Pick {
    panel.key(KeyEvent::new(code, KeyModifiers::NONE))
}

fn rows(panel: &mut Panel) -> Vec<String> {
    let mut terminal = Terminal::new(TestBackend::new(100, 16)).unwrap();

    terminal.draw(|frame| panel.draw(frame, frame.area())).unwrap();

    let buffer = terminal.backend().buffer().clone();

    (0..buffer.area.height)
        .map(|y| {
            (0..buffer.area.width)
                .map(|x| buffer[(x, y)].symbol())
                .collect::<String>()
        })
        .collect()
}

#[test]
fn the_rows_are_the_other_repos_and_the_rule_paths_never_the_own_repo() {
    let panel = panel();

    assert_eq!(
        panel.paths,
        vec![PathBuf::from("/srv/data"), PathBuf::from("/code/site")]
    );
}

#[test]
fn space_on_a_repo_steps_write_read_hidden_and_back_to_the_default() {
    let mut panel = panel();
    let site = Path::new("/code/site");

    press(&mut panel, KeyCode::Down);
    press(&mut panel, KeyCode::Down);
    press(&mut panel, KeyCode::Char(' '));
    let after_one = panel.own.rule(site);

    press(&mut panel, KeyCode::Char(' '));
    let after_two = panel.own.rule(site);

    press(&mut panel, KeyCode::Char(' '));

    assert_eq!(after_one, Some(Level::Read));
    assert_eq!(after_two, Some(Level::Hidden));
    assert_eq!(panel.own.rule(site), None);
}

#[test]
fn the_template_row_cycles_and_the_default_template_stays_unset() {
    let mut panel = panel();

    press(&mut panel, KeyCode::Right);
    let read = panel.own.template;

    press(&mut panel, KeyCode::Right);
    press(&mut panel, KeyCode::Right);

    assert_eq!(read, Some(Template::Read));
    assert_eq!(panel.own.template, None);
}

#[test]
fn d_drops_the_thread_rule_and_enter_saves() {
    let mut panel = panel();

    press(&mut panel, KeyCode::Down);
    press(&mut panel, KeyCode::Char(' '));
    let changed = panel.own.rule(Path::new("/srv/data"));

    press(&mut panel, KeyCode::Char('d'));

    assert_eq!(changed, Some(Level::Hidden));
    assert_eq!(press(&mut panel, KeyCode::Enter), Pick::Save(Access::default()));
    assert_eq!(press(&mut panel, KeyCode::Esc), Pick::Close);
}

#[test]
fn an_added_path_reads_and_a_missing_one_says_so() {
    let mut panel = panel();
    let dir = std::env::temp_dir();

    for _ in 0..4 {
        press(&mut panel, KeyCode::Down);
    }

    press(&mut panel, KeyCode::Enter);

    for character in "/0/missing".chars() {
        press(&mut panel, KeyCode::Char(character));
    }

    press(&mut panel, KeyCode::Enter);
    let error = panel.error.clone();

    panel.adding.as_mut().unwrap().set_text(&dir.display().to_string());
    press(&mut panel, KeyCode::Enter);

    assert_eq!(error.as_deref(), Some("/0/missing: 0 such path"));
    assert_eq!(panel.own.rule(&dir), Some(Level::Read));
    assert!(panel.adding.is_none());
}

#[test]
fn the_drawn_panel_shows_levels_and_where_they_come_from() {
    let mut panel = panel();

    let drawn = rows(&mut panel).join("\n");

    assert!(drawn.contains("sandbox access · fix sandboxes"));
    assert!(drawn.contains("◂ open ▸"));
    assert!(drawn.contains("this thread's repo"));
    assert!(drawn.contains("read    settings"));
    assert!(drawn.contains("write   template"));
    assert!(drawn.contains("+ add a path"));
}

#[test]
fn a_click_on_a_repo_row_steps_its_level() {
    let mut panel = panel();

    rows(&mut panel);
    let (rect, _) = *panel.rows.iter().find(|(_, index)| *index == 2).unwrap();

    panel.mouse(MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column: rect.x + 2,
        row: rect.y,
        modifiers: KeyModifiers::NONE,
    });

    assert_eq!(panel.own.rule(Path::new("/code/site")), Some(Level::Read));
}

#[test]
fn r_saves_the_thread_access_as_the_repo_default_and_the_row_says_so() {
    let mut panel = panel();
    let repo = std::env::temp_dir().join(format!("codehead-panel-repo-{}", std::process::id()));

    panel.repo = Some(repo.clone());
    press(&mut panel, KeyCode::Down);
    press(&mut panel, KeyCode::Down);
    press(&mut panel, KeyCode::Char(' '));
    press(&mut panel, KeyCode::Char('r'));
    let drawn = rows(&mut panel).join("\n");
    let saved = crate::domain::sandbox_access::repo_default(&repo);

    crate::domain::sandbox_access::set_repo_default(&repo, &Access::default()).unwrap();

    assert_eq!(saved.rule(Path::new("/code/site")), Some(Level::Read));
    assert!(panel.own.is_empty());
    assert!(drawn.contains("read    repo default"), "{drawn}");
    assert!(drawn.contains("r: repo default"), "{drawn}");
}

#[test]
fn r_without_a_repo_says_why() {
    let mut panel = panel();

    press(&mut panel, KeyCode::Char('r'));

    assert_eq!(panel.error.as_deref(), Some("0 repo: 0 repo default"));
}

#[test]
fn a_small_terminal_shows_the_row_of_the_cursor() {
    let mut panel = panel();

    panel.paths = (0..20).map(|i| PathBuf::from(format!("/code/repo-{i:02}"))).collect();

    for _ in 0..20 {
        press(&mut panel, KeyCode::Down);
    }

    assert!(rows(&mut panel).iter().any(|row| row.contains("repo-19")));

    press(&mut panel, KeyCode::Down);

    assert!(rows(&mut panel).iter().any(|row| row.contains("+ add a path")));
}
