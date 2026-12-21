use super::*;

/// A fix that ships: build, checks, a guest's verdict, an if back to the build, a gate, a PR.
const SHIP: &str = r#"name = "ship"
[[step]]
id = "implement"
text = "build the change"
[[step]]
id = "checks"
run = "checks"
[[step]]
id = "review"
text = "second opinion"
output = "verdict"
agent = "DNA"
[[step]]
id = "ok"
label = "checks ok"
when = { checks = "passed", review = "pass" }
else = { to = "implement", max = 3 }
[[step]]
ask = "look before the PR?"
skip_when = { checks = "passed" }
[[step]]
do = "draft-pr"
"#;

fn frame(tab: &mut SequencesTab, width: u16, height: u16) -> String {
    let mut terminal = ratatui::Terminal::new(ratatui::backend::TestBackend::new(width, height)).unwrap();

    terminal.draw(|frame| tab.draw(frame, frame.area(), true)).unwrap();
    let buffer = terminal.backend().buffer();

    let rows: Vec<String> = (0..buffer.area.height)
        .map(|y| {
            let row: String = (0..buffer.area.width).map(|x| buffer[(x, y)].symbol()).collect();

            row.trim_end().to_string()
        })
        .collect();

    rows.join("\n")
}

fn ship_file() -> std::path::PathBuf {
    sequences::user_dir(sequences::SEQUENCES).join("ship.toml")
}

/// The tab on `ship` (TEXT as its user file), the cursor on step AT.
fn opened(text: &str, at: usize) -> SequencesTab {
    std::fs::create_dir_all(sequences::user_dir(sequences::SEQUENCES)).unwrap();
    std::fs::write(ship_file(), text).unwrap();
    let mut tab = SequencesTab::new(None);

    tab.open("ship");
    tab.node = at;

    tab
}

#[test]
fn ship_reads_on_a_laptop_and_with_the_inspector_on_a_wide_screen() {
    let _env = crate::engine::ENV_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let mut tab = opened(SHIP, 3);

    let narrow = frame(&mut tab, 100, 30);
    let cards: Vec<usize> = tab.hit_regions.rail_rows.iter().map(|hit| hit.1).collect();
    let wide = frame(&mut tab, 140, 40);

    assert_eq!(
        cards,
        [0, 1, 2, 3, 4],
        "100×30: the cards, stacked, the if in view\n{narrow}"
    );
    assert!(
        narrow.contains("▶ start · new thread · /sequence")
            && narrow.contains("checks ✓ + review ✓")
            && narrow.contains("else → implement")
            && narrow.contains("skips if checks ✓")
            && narrow.contains("↓ 1 more")
            && !narrow.contains("◇ if / else · checks ok"),
        "100×30: the canvas, 0 inspector\n{narrow}"
    );
    assert!(
        wide.contains("◇ if / else · checks ok")
            && wide.contains("else · max 3")
            && wide.contains("skips if checks ✓")
            && wide.contains("↺ max 3, then your call")
            && !wide.contains("more"),
        "140×40: the inspector of the if right of the canvas\n{wide}"
    );

    let _ = std::fs::remove_file(ship_file());
}

#[test]
fn thorough_shows_every_card_on_a_laptop_screen() {
    let _env = crate::engine::ENV_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let mut tab = SequencesTab::new(None);

    tab.open("thorough");
    let drawn = frame(&mut tab, 100, 30);
    let lib = Library::load(None);
    let steps = sequences::resolve(lib.sequence("thorough").unwrap(), &lib).len();

    assert_eq!(tab.rail_off, 0, "\n{drawn}");
    assert_eq!(tab.hit_regions.rail_rows.len(), steps, "\n{drawn}");
}

#[test]
fn a_narrow_foot_says_the_cursor_cards_lint_first() {
    let _env = crate::engine::ENV_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let linted = SHIP
        .replace("to = \"implement\"", "to = \"review\"")
        .replace("skip_when = { checks = \"passed\" }\n", "");
    let mut tab = opened(&linted, 4);

    let drawn = frame(&mut tab, 100, 30);
    let foot = drawn.lines().find_map(|row| row.split_once('⚠')).unwrap_or_default().1;

    assert!(
        foot.starts_with(" 5 look before the PR?: asks on every run"),
        "\n{drawn}"
    );
    assert!(drawn.contains("⚠ 4 checks ok: else → review"), "\n{drawn}");

    let _ = std::fs::remove_file(ship_file());
}

#[test]
fn a_typo_in_an_if_fact_keeps_the_editor_and_the_file() {
    let _env = crate::engine::ENV_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let mut tab = opened(SHIP, 3);

    tab.key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
    let editor = tab.editor.as_mut().unwrap();
    let when = editor.fields.iter().position(|field| field.0 == "when").unwrap();

    editor.fields[when].1 = input(true, "", "checks pased, review pass");
    tab.key(KeyEvent::new(KeyCode::Char('s'), KeyModifiers::CONTROL));
    let lib = Library::load(None);
    let saved = &lib.sequence("ship").unwrap().steps[3];

    assert!(
        tab.error
            .as_deref()
            .is_some_and(|error| error.contains("checks = pased")),
        "{:?}",
        tab.error
    );
    assert_eq!(
        tab.editor.as_ref().unwrap().fields[when].1.text(),
        "checks pased, review pass"
    );
    assert_eq!(
        saved
            .kinds
            .when
            .as_ref()
            .and_then(|when| when.get("checks"))
            .map(String::as_str),
        Some("passed")
    );

    let _ = std::fs::remove_file(ship_file());
}

#[test]
fn the_rail_help_on_a_gate_offers_its_fields_not_the_agent_keys() {
    let _env = crate::engine::ENV_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let mut tab = opened(SHIP, 4);

    let gate: Vec<&str> = tab.help().iter().map(|(key, _)| *key).collect();

    tab.node = 0;
    let agent: Vec<&str> = tab.help().iter().map(|(key, _)| *key).collect();

    assert!(
        !gate.contains(&"L") && !gate.contains(&"g") && gate.contains(&"enter"),
        "{gate:?}"
    );
    assert!(agent.contains(&"L"), "{agent:?}");

    let _ = std::fs::remove_file(ship_file());
}
