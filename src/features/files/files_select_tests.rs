use super::*;
use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::crossterm::event::MouseButton;

fn drawn(view: &mut View) -> Vec<String> {
    let mut terminal = Terminal::new(TestBackend::new(100, 16)).unwrap();

    // the preview renders off the UI thread: drawn until its text shows (max 5 s)
    let end = Instant::now() + Duration::from_secs(5);

    loop {
        terminal.draw(|frame| view.draw(frame, frame.area())).unwrap();
        let buffer = terminal.backend().buffer();
        let rows: Vec<String> = (0..16)
            .map(|y| (0..100).map(|x| buffer[(x, y)].symbol()).collect())
            .collect();

        if rows.iter().any(|row| row.contains("hello world")) || Instant::now() > end {
            return rows;
        }

        let _ = view.poll();
    }
}

fn mouse(view: &mut View, kind: MouseEventKind, column: u16, row: u16) {
    view.mouse(MouseEvent {
        kind,
        column,
        row,
        modifiers: KeyModifiers::NONE,
    });
}

#[test]
fn a_drag_over_the_text_preview_copies_the_text() {
    let dir = std::env::temp_dir().join(format!("codehead-files-select-{}", std::process::id()));
    let file = dir.join("notes.txt");

    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(&file, "hello world\nsecond line\n").unwrap();
    let mut view = View::attachments(&dir);

    view.set_attached(&[("[1]".into(), file.clone())]);
    let rows = drawn(&mut view);
    let y = rows
        .iter()
        .position(|row| row.contains("hello world"))
        .expect("text drawn") as u16;
    let x = rows[usize::from(y)].find("hello").unwrap() as u16;

    mouse(&mut view, MouseEventKind::Down(MouseButton::Left), x, y);
    mouse(&mut view, MouseEventKind::Drag(MouseButton::Left), x + 4, y);
    mouse(&mut view, MouseEventKind::Up(MouseButton::Left), x + 4, y);

    assert_eq!(crate::infra::clip::LAST.with_borrow(Clone::clone), "hello");
    assert_eq!(view.take_toast().as_deref(), Some("copied 5 chars"));

    let _ = std::fs::remove_dir_all(dir);
}

/// A markdown file's code block: a click on its ` copy ` button copies the block.
#[test]
fn a_click_on_the_copy_button_of_a_markdown_code_block_copies_it() {
    let dir = std::env::temp_dir().join(format!("codehead-files-copy-{}", std::process::id()));
    let file = dir.join("notes.md");

    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(&file, "hello world\n\n```sh\njust check\n```\n").unwrap();
    let mut view = View::attachments(&dir);

    view.set_attached(&[("[1]".into(), file.clone())]);
    let rows = drawn(&mut view);
    let (y, row) = rows
        .iter()
        .enumerate()
        .find(|(_, row)| row.trim_end().ends_with(" copy"))
        .unwrap_or_else(|| panic!("0 copy button: {rows:#?}"));
    let cells: Vec<char> = row.chars().collect();
    let x = cells
        .windows(6)
        .position(|cell| cell.iter().collect::<String>() == " copy ")
        .unwrap()
        + 2;

    mouse(&mut view, MouseEventKind::Down(MouseButton::Left), x as u16, y as u16);
    mouse(&mut view, MouseEventKind::Up(MouseButton::Left), x as u16, y as u16);

    assert_eq!(crate::infra::clip::LAST.with_borrow(Clone::clone), "just check");
    assert_eq!(view.take_toast().as_deref(), Some("copied 10 chars"));

    let _ = std::fs::remove_dir_all(dir);
}
