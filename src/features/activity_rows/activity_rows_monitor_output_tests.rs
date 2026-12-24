use super::*;

fn fixture(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("codehead-output-pane-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);

    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// `row 1` … `row COUNT`, 1 per line.
fn rows_text(count: usize) -> String {
    (1..=count).map(|i| format!("row {i}")).collect::<Vec<_>>().join("\n") + "\n"
}

/// Ticks until the pane's text changed (its read runs on a thread): 5 s at most.
fn settle(pane: &mut OutputPane, path: &str) {
    for _ in 0..500 {
        if pane.tick(Some(path)) {
            return;
        }

        std::thread::sleep(Duration::from_millis(10));
    }

    panic!("0 change of the pane in 5 s");
}

fn drawn(pane: &mut OutputPane, width: u16, height: u16) -> Vec<String> {
    let mut term = ratatui::Terminal::new(ratatui::backend::TestBackend::new(width, height)).unwrap();

    term.draw(|frame| pane.draw(frame, Rect::new(0, 0, width, height)))
        .unwrap();

    let buffer = term.backend().buffer();

    (0..height)
        .map(|y| {
            (0..width)
                .map(|x| buffer[(x, y)].symbol())
                .collect::<String>()
                .trim_end()
                .to_string()
        })
        .collect()
}

#[test]
fn the_pane_follows_the_end_of_a_growing_file() {
    let dir = fixture("follow");
    let path = dir.join("b1.output");
    let file = path.to_str().unwrap();

    std::fs::write(&path, rows_text(10)).unwrap();

    let mut pane = OutputPane::default();

    settle(&mut pane, file);

    let rows = drawn(&mut pane, 40, 4);

    assert!(
        rows[0].starts_with("output · ") && rows[0].ends_with("live"),
        "{rows:?}"
    );
    assert_eq!(rows[1..], ["row 8", "row 9", "row 10"]);

    // the file grows: the next read (0 wait in the test) shows its new end
    std::fs::write(&path, rows_text(12)).unwrap();
    pane.read_at = None;
    settle(&mut pane, file);

    assert_eq!(drawn(&mut pane, 40, 4)[1..], ["row 10", "row 11", "row 12"]);

    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn a_scrolled_pane_keeps_its_rows_until_end() {
    let dir = fixture("scroll");
    let path = dir.join("b1.output");
    let file = path.to_str().unwrap();

    std::fs::write(&path, rows_text(10)).unwrap();

    let mut pane = OutputPane::default();

    settle(&mut pane, file);
    pane.scroll(2);

    let rows = drawn(&mut pane, 60, 4);

    assert!(rows[0].contains("2 rows up"), "{rows:?}");
    assert_eq!(rows[1..], ["row 6", "row 7", "row 8"]);

    // new rows come in below: the rows on screen stay
    std::fs::write(&path, rows_text(13)).unwrap();
    pane.read_at = None;
    settle(&mut pane, file);

    assert_eq!(drawn(&mut pane, 60, 4)[1..], ["row 6", "row 7", "row 8"]);

    // above the 1st row: the scroll stops there
    pane.scroll(500);

    assert_eq!(drawn(&mut pane, 60, 4)[1..], ["row 1", "row 2", "row 3"]);

    pane.follow();

    assert_eq!(drawn(&mut pane, 60, 4)[1..], ["row 11", "row 12", "row 13"]);

    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn terminal_control_text_draws_as_its_last_state() {
    let text = "a\tb\r\nBuilding 1/9\rBuilding 9/9\r\n\u{1b}[32mok\u{1b}[0m \u{7}done\n";

    assert_eq!(printable(text), "a    b\nBuilding 9/9\n\u{1b}[32mok\u{1b}[0m done");

    let dir = fixture("control");
    let path = dir.join("b1.output");

    std::fs::write(&path, text).unwrap();

    let mut pane = OutputPane::default();

    settle(&mut pane, path.to_str().unwrap());

    assert_eq!(drawn(&mut pane, 40, 4)[1..], ["a    b", "Building 9/9", "ok done"]);

    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn a_missing_file_and_a_watch_without_one_say_so() {
    let dir = fixture("missing");
    let mut pane = OutputPane::default();

    assert_eq!(pane.rows(), 1);
    assert!(drawn(&mut pane, 80, 2)[0].contains("0 file of this watch"));

    let none = dir.join("none.output");

    assert!(!pane.tick(Some(none.to_str().unwrap())));

    let rows = drawn(&mut pane, 80, 3);

    assert!(rows[0].starts_with("output · 0 B"), "{rows:?}");
    assert_eq!(rows[1], "0 output file (yet)");
    assert_eq!(pane.rows(), 2);

    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn a_scrolled_pane_keeps_its_rows_past_the_read_limit() {
    let dir = fixture("limit");
    let path = dir.join("b1.output");
    let file = path.to_str().unwrap();

    std::fs::write(&path, rows_text(20_000)).unwrap();

    let mut pane = OutputPane::default();

    settle(&mut pane, file);
    pane.scroll(2);

    assert_eq!(drawn(&mut pane, 60, 4)[1..], ["row 19996", "row 19997", "row 19998"]);

    std::fs::write(&path, rows_text(20_005)).unwrap();
    pane.read_at = None;
    settle(&mut pane, file);

    assert_eq!(drawn(&mut pane, 60, 4)[1..], ["row 19996", "row 19997", "row 19998"]);

    std::fs::remove_dir_all(dir).unwrap();
}
