use super::*;

/// 40 threads in 6 repos, long titles.
fn threads() -> Vec<Item> {
    (0..40)
        .map(|i| Item {
            label: format!("thread {i} with a title long enough to fill a wide dropdown row"),
            detail: "feat/some-branch-name · 2h".into(),
            insert: format!("thread {i}"),
            time: i,
            group: format!("/r/repo-with-a-long-name-{}", i % 6),
            id: format!("id{i}"),
            ..Default::default()
        })
        .collect()
}

/// `>mention` → `threads` → a repo → its threads: 4 levels open.
fn four_levels(text: &str) -> (TextArea, Command) {
    let mut input = TextArea::new(false, "");
    let mut command = Command::default();

    input.set_text(text);
    input.move_end();
    super::open_test_repos(&input, &mut command, threads(), "/r/repo-with-a-long-name-0");
    super::key(&mut command, &mut input, KeyCode::Enter);

    (input, command)
}

/// What is wrong with the dropdowns of 4 open levels on a WIDTH x HEIGHT screen, the `>` at the
/// left or at the right edge of the prompt (3 rows, 1 row below it).
fn faults(width: u16, height: u16, right: bool) -> Vec<String> {
    let text = if right {
        format!("{} >", "x".repeat(width.saturating_sub(6) as usize))
    } else {
        "see >".into()
    };

    let (mut input, mut command) = four_levels(&text);
    let prompt = Rect::new(0, height.saturating_sub(4), width, 3.min(height));

    super::screen(&mut command, &mut input, width, height, prompt);

    let room = prompt.y.max(height.saturating_sub(prompt.bottom()));
    let mut found = placement_faults(&command.areas, Rect::new(0, 0, width, height), prompt);

    if room >= 3 && command.areas.is_empty() {
        found.push(format!("0 levels drawn, {room} rows of room"));
    }

    found
        .into_iter()
        .map(|fault| format!("{width}x{height} right={right}: {fault}"))
        .collect()
}

/// AREAS out of SCREEN, over PROMPT, over each other.
fn placement_faults(areas: &[Rect], screen: Rect, prompt: Rect) -> Vec<String> {
    let mut found = Vec::new();

    for (i, area) in areas.iter().enumerate() {
        if screen.union(*area) != screen {
            found.push(format!("out of screen {area:?}"));
        }

        if area.intersects(prompt) {
            found.push(format!("over the prompt {area:?}"));
        }

        if let Some(other) = areas[i + 1..].iter().find(|other| area.intersects(**other)) {
            found.push(format!("overlap {area:?} {other:?}"));
        }
    }

    found
}

#[test]
fn four_levels_fit_any_screen_without_overlap() {
    let found: Vec<String> = (8..=200u16)
        .step_by(7)
        .flat_map(|width| (4..=60u16).map(move |height| (width, height)))
        .flat_map(|(width, height)| [false, true].map(|right| faults(width, height, right)))
        .flatten()
        .collect();

    assert_eq!(found, Vec::<String>::new());
}

#[test]
fn small_screen_open_level_only() {
    let (mut input, mut command) = four_levels("see >");
    let prompt = Rect::new(0, 8, 40, 3);

    let drawn = super::screen(&mut command, &mut input, 40, 12, prompt);

    assert_eq!(command.areas.len(), 1);
    assert!(drawn.contains("threads › repo-with"), "{drawn}");
}

#[test]
fn wide_screen_every_level() {
    let (mut input, mut command) = four_levels("see >");
    let prompt = Rect::new(0, 36, 200, 3);

    super::screen(&mut command, &mut input, 200, 40, prompt);

    assert_eq!(command.areas.len(), 4);
}
