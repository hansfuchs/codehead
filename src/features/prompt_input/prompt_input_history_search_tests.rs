use super::*;

#[test]
fn history_files_parse() {
    assert_eq!(
        fish("- cmd: ls -la\n  when: 1\n- cmd: echo a\\nb\n"),
        vec!["ls -la", "echo a\nb"]
    );
    assert_eq!(fish("- cmd: printf 'a\\\\nb'\n"), vec!["printf 'a\\nb'"]);
    assert_eq!(
        zsh_lines(": 1700000000:0;git status\nplain\n: 1:0;for x in 1\\\ndo\n"),
        vec!["git status", "plain", "for x in 1\ndo"]
    );
}

#[test]
fn the_thread_comes_first_dupes_go_and_enter_picks() {
    let mut search = HistSearch {
        fzf: false,
        ..Default::default()
    };

    search.open(vec!["cargo test".into(), "just build".into()], "");
    search.poll();

    assert_eq!(
        &search.matches[..2],
        &["just build".to_string(), "cargo test".to_string()]
    );

    search.input_changed("!cargo");
    search.poll();

    assert_eq!(search.matches.first().map(String::as_str), Some("cargo test"));
    assert!(search.key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE)));
    assert_eq!(search.picked.as_deref(), Some("! cargo test"));
    assert!(!search.is_open());
}

#[test]
fn out_of_shell_mode_closes() {
    let mut search = HistSearch {
        fzf: false,
        ..Default::default()
    };

    search.open(vec![], "x");
    search.input_changed("no bang");

    assert!(!search.is_open());
}

#[test]
fn fzf_ranks_when_present() {
    if !crate::infra::paths::on_path("fzf") {
        return;
    }

    let all: Vec<String> = ["git push", "cargo build --release", "echo cbr"]
        .map(String::from)
        .to_vec();
    let matches = fzf_filter(&all, "cargo rel").unwrap();

    assert_eq!(matches, vec!["cargo build --release"]);
    assert_eq!(fzf_filter(&all, "zzzz").unwrap(), Vec::<String>::new());
}

#[test]
fn a_click_takes_the_match_under_it() {
    let mut search = HistSearch {
        fzf: false,
        ..Default::default()
    };
    let mut terminal = ratatui::Terminal::new(ratatui::backend::TestBackend::new(80, 20)).unwrap();

    search.open(vec!["cargo test --zq".into(), "cargo build --zq".into()], "zq");
    search.poll();

    let wanted = search.matches[1].clone();

    terminal
        .draw(|frame| search.render(frame, frame.area(), Rect::new(0, 18, 80, 1)))
        .unwrap();
    let (rect, _) = *search.rows.iter().find(|(_, index)| *index == 1).unwrap();

    assert!(search.mouse(MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column: rect.x,
        row: rect.y,
        modifiers: KeyModifiers::NONE,
    }));
    assert_eq!(search.picked, Some(format!("! {wanted}")));
    assert!(!search.is_open());
}
