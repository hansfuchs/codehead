use super::*;
use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::crossterm::event::MouseButton;

const MADE: &str = "https://claude.ai/artifact/5fzzoTzRGmh3jFnK72JgBg";
const LINKED: &str = "https://shop.grok.me/cart";

/// A thread whose agent wrote src/a.rs, published a page, then linked another one.
struct WebThread {
    view: View,
    thread: store::Thread,
    dir: PathBuf,
}

impl WebThread {
    fn new(tag: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("codehead-fweb-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);

        std::fs::create_dir_all(dir.join("src")).unwrap();
        std::fs::write(dir.join("src/a.rs"), "fn a() {}").unwrap();
        let thread = store::Thread::new("f", "t", &dir, vec!["ada".into()]);

        std::fs::create_dir_all(store::thread_dir(&thread.id)).unwrap();
        thread.save().unwrap();

        let tool = |id: &str, name: &str, input: serde_json::Value| Kind::Tool {
            id: id.into(),
            name: name.into(),
            input,
        };

        for kind in [
            tool("1", "Write", serde_json::json!({"file_path": dir.join("src/a.rs")})),
            tool("2", "mcp__claude-artifacts__publish_files", serde_json::json!({})),
            Kind::ToolResult {
                id: "2".into(),
                ok: true,
                output: format!(
                    "{{\"slug\":\"s1\",\"read\":\"owner\",\"title\":\"Signup plan\",\"url\":\"{MADE}\"}}\nsay updated"
                ),
            },
            Kind::Text {
                text: format!("[Cart prototype]({LINKED})"),
            },
        ] {
            store::append(&thread.id, &store::Event::new(Some("ada"), kind)).unwrap();
        }

        Self {
            view: View::new(&thread.id, &dir),
            thread,
            dir,
        }
    }

    fn key(&mut self, code: KeyCode) -> Act {
        self.view.key(KeyEvent::new(code, KeyModifiers::NONE))
    }

    fn rows(&mut self) -> Vec<String> {
        let mut terminal = Terminal::new(TestBackend::new(120, 16)).unwrap();

        terminal.draw(|frame| self.view.draw(frame, frame.area())).unwrap();
        let buffer = terminal.backend().buffer().clone();

        (0..16)
            .map(|y| (0..120).map(|x| buffer[(x, y)].symbol()).collect::<String>())
            .collect()
    }
}

impl Drop for WebThread {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(store::thread_dir(&self.thread.id));
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn row_of(rows: &[String], text: &str) -> usize {
    rows.iter()
        .position(|row| row.contains(text))
        .unwrap_or_else(|| panic!("{text}: {rows:#?}"))
}

#[test]
fn pages_are_on_top_the_made_ones_first_with_a_card() {
    let _env = crate::engine::ENV_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let mut web = WebThread::new("card");
    let rows = web.rows();

    let order = [
        "web artifacts",
        "◈ Signup plan",
        "↗ Cart prototype",
        "repo changes",
        "src/a.rs",
    ]
    .map(|text| row_of(&rows, text));

    assert!(order.is_sorted(), "{rows:#?}");

    for text in [MADE, "ada", "now · published", "only you"] {
        row_of(&rows, text);
    }

    web.key(KeyCode::Char('j'));
    let rows = web.rows();

    row_of(&rows, LINKED);
    row_of(&rows, "linked, not published here");
}

#[test]
fn the_keys_open_the_browser_and_hand_on_the_link() {
    let _env = crate::engine::ENV_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let mut web = WebThread::new("keys");

    web.rows();

    assert_eq!(web.key(KeyCode::Char('e')), Act::Browse(MADE.into()));
    assert_eq!(web.key(KeyCode::Enter), Act::Prompt(MADE.into()));
    assert_eq!(web.view.relative(Path::new(MADE)), MADE, "y copies the link");

    // a file below: still the IDE
    web.key(KeyCode::Char('G'));

    assert_eq!(web.key(KeyCode::Char('e')), Act::Open(web.dir.join("src/a.rs")));
}

#[test]
fn the_menu_of_a_page_has_the_browser_and_0_yazi() {
    let _env = crate::engine::ENV_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let mut web = WebThread::new("menu");

    web.rows();
    let (title, items) = web.view.ctx_items();
    let labels: Vec<&str> = items.iter().map(|item| item.label.as_str()).collect();

    assert_eq!(title, "Signup plan");
    assert_eq!(
        labels[..3],
        ["open in the browser", "the link into the prompt", "copy the link"]
    );
    assert!(!labels.iter().any(|label| label.contains("yazi")), "{labels:?}");
    assert_eq!(web.view.ctx_cmd("yazi"), Act::Yazi(web.dir.clone()));
}

#[test]
fn the_filter_finds_a_page_by_title_and_by_link() {
    let _env = crate::engine::ENV_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let mut web = WebThread::new("filter");

    web.rows();

    for (query, hit) in [("signup", MADE), ("grok.me", LINKED)] {
        web.view.key(KeyEvent::new(KeyCode::Char('f'), KeyModifiers::CONTROL));

        for letter in query.chars() {
            web.key(KeyCode::Char(letter));
        }

        web.key(KeyCode::Enter);

        assert_eq!(web.key(KeyCode::Char('e')), Act::Browse(hit.into()), "{query}");

        web.view.key(KeyEvent::new(KeyCode::Char('f'), KeyModifiers::CONTROL));
        web.key(KeyCode::Esc);
    }
}

#[test]
fn a_click_picks_a_page() {
    let _env = crate::engine::ENV_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let mut web = WebThread::new("click");
    let rows = web.rows();

    web.view.mouse(MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column: 4,
        row: row_of(&rows, "Cart prototype") as u16,
        modifiers: KeyModifiers::NONE,
    });

    assert_eq!(web.key(KeyCode::Char('e')), Act::Browse(LINKED.into()));
}

#[test]
fn the_cursor_stays_on_a_link_that_differs_by_a_slash() {
    let _env = crate::engine::ENV_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let mut web = WebThread::new("slash");
    let slashed = format!("{LINKED}/");
    let at = store::Event::new(Some("ada"), Kind::Text { text: slashed.clone() });

    store::append(&web.thread.id, &store::Event { ts: 1_000, ..at }).unwrap();
    web.rows();
    web.key(KeyCode::Char('j'));
    web.key(KeyCode::Char('j'));

    assert_eq!(web.key(KeyCode::Char('e')), Act::Browse(slashed.clone()));

    let text = "https://new.grok.me".to_string();

    store::append(&web.thread.id, &store::Event::new(Some("ada"), Kind::Text { text })).unwrap();
    web.key(KeyCode::Char('r'));
    row_of(&web.rows(), "new.grok.me");

    assert_eq!(web.key(KeyCode::Char('e')), Act::Browse(slashed));
}

#[test]
fn a_long_title_shows_its_start() {
    let _env = crate::engine::ENV_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let mut web = WebThread::new("long");
    let text = format!("[{}]({LINKED}/2)", "Quarterly numbers of every region and team");

    store::append(&web.thread.id, &store::Event::new(Some("ada"), Kind::Text { text })).unwrap();
    let rows = web.rows();

    assert!(rows[row_of(&rows, "↗ Quarterly")].contains('…'), "{rows:#?}");
}
