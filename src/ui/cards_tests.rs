use super::*;

fn agent(name: &str, harness: &str) -> Agent {
    Agent {
        name: name.into(),
        harness: harness.into(),
        account: None,
        model: None,
        color: None,
        mode: String::new(),
        prompt: None,
        last_seen: None,
        unsandboxed: false,
        space: None,
    }
}

#[test]
fn grouped_by_harness_a_to_z() {
    let agents = [
        agent("nova", "codex"),
        agent("Amon", "claude"),
        agent("lilith", "claude"),
    ];
    let all = groups(&agents, |_| true);

    assert_eq!(all, vec![("claude".into(), vec![1, 2]), ("codex".into(), vec![0])]);

    let filtered = groups(&agents, |agent| matches(agent, "cod"));

    assert_eq!(filtered, vec![("codex".into(), vec![0])]);

    // 2 columns of 20 in 41: claude in 1 row, codex below
    let wide = grid(&groups(&agents, |_| true), 20, CARD_H, 41);

    assert_eq!(wide.heads, vec![(0, "claude · 2".into()), (8, "codex · 1".into())]);
    assert_eq!(wide.places, vec![(1, 0, 1), (2, 21, 1), (0, 0, 9)]);
    assert_eq!(wide.height, 15);

    // tight: the next heading right below the cards
    let tight = tight_grid(&groups(&agents, |_| true), 20, CARD_H, 41);

    assert_eq!(tight.heads, vec![(0, "claude · 2".into()), (7, "codex · 1".into())]);
    assert_eq!(tight.places, vec![(1, 0, 1), (2, 21, 1), (0, 0, 8)]);
    assert_eq!(tight.height, 14);
}

#[test]
fn the_name_row_ends_in_the_sandbox_badge_yellow_when_off() {
    use crate::infra::sandbox::Status;

    let on = badged_row("amon", 30, &Status::Os, theme::bold());
    let off = badged_row(
        "amon",
        30,
        &Status::Missing("bwrap not installed".into()),
        theme::bold(),
    );

    assert_eq!(on[0].content.trim(), "amon");
    assert_eq!(on[1].content, " ⛨ os");
    assert_eq!(off[1].content, " ⚠ unsandboxed");
    assert_eq!(off[1].style.fg, Some(theme::pal().yellow));
    assert_ne!(on[1].style.fg, Some(theme::pal().yellow));
}

#[test]
fn an_agent_whose_file_turns_the_sandbox_off_is_unsandboxed() {
    let status = crate::infra::sandbox::status(true);

    assert_eq!(status.map(|status| status.badge()), Some("⚠ unsandboxed".to_string()));
}

#[test]
fn an_account_is_a_group_of_its_own_and_matches_its_name() {
    let mut work = agent("vex", "claude");

    work.account = Some("work".into());
    let agents = [agent("Amon", "claude"), work];
    let all = groups(&agents, |_| true);
    let filtered = groups(&agents, |agent| matches(agent, "work"));

    assert_eq!(all, vec![("claude".into(), vec![0]), ("claude@work".into(), vec![1])]);
    assert_eq!(filtered, vec![("claude@work".into(), vec![1])]);
}

/// Picked, the cursor elsewhere: the solid bg on the name row only, from the 1st text column,
/// 0 underline in it.
#[test]
fn a_picked_card_is_solid_on_the_name_row_from_the_1st_text_column_with_0_underline() {
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;

    let amon = agent("amon", "claude");
    let color = agents::color(None);
    let rows = ["amon".to_string(), "claude".to_string()];
    let area = Rect::new(0, 0, 30, crate::ui::sprites::HEIGHT as u16);
    let mut terminal = Terminal::new(TestBackend::new(30, area.height)).unwrap();

    terminal
        .draw(|frame| {
            let look = Look {
                cur: false,
                lit: true,
                pad: false,
                state: crate::domain::avatar::Status::Idle,
                title: Some(Span::styled("2", theme::fg(color))),
            };

            draw(frame, area, &amon, &rows, look);
        })
        .unwrap();

    let buf = terminal.backend().buffer();
    let text_start = crate::ui::sprites::WIDTH as u16 + TEXT_GAP;

    assert_eq!(buf[(text_start, 0)].symbol(), "a");
    assert!((0..text_start).all(|x| buf[(x, 0)].bg != color));
    assert!((text_start..area.width).all(|x| buf[(x, 0)].bg == color));
    assert!((0..area.width).all(|x| buf[(x, 1)].bg != color));
    assert!((0..area.width).all(|x| !buf[(x, 0)].modifier.contains(Modifier::UNDERLINED)));
}

/// A padded card under the cursor: the tint on the name row only, 1 row below the card's top.
#[test]
fn a_padded_card_under_the_cursor_tints_the_name_row_only() {
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;

    let amon = agent("amon", "claude");
    let rows = ["amon".to_string(), "claude".to_string()];
    let area = Rect::new(0, 0, 30, CARD_H);
    let mut terminal = Terminal::new(TestBackend::new(30, area.height)).unwrap();

    terminal
        .draw(|frame| {
            let look = Look {
                cur: true,
                lit: false,
                pad: true,
                state: crate::domain::avatar::Status::Idle,
                title: None,
            };

            draw(frame, area, &amon, &rows, look);
        })
        .unwrap();

    let buf = terminal.backend().buffer();
    let last = area.width - 1;
    let tinted: Vec<u16> = (0..area.height)
        .filter(|&y| buf[(last, y)].bg != buf[(0, y)].bg)
        .collect();

    assert_eq!(tinted, [1]);
}
