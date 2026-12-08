use super::*;

fn card(id: &str, state: &str, activity: u64) -> Card {
    Card {
        id: id.into(),
        title: id.into(),
        state: state.into(),
        activity,
        ..Default::default()
    }
}

#[test]
fn a_card_with_an_open_question_shows_blocked_also_while_its_turn_runs() {
    let base = card("t", "open", 0);
    let card = Card {
        agents: crate::domain::thread_card::AgentActivity {
            busy: true,
            blocked: true,
            live: 1,
            ..base.agents
        },
        ..base
    };
    let mut buf = ratatui::buffer::Buffer::empty(ratatui::layout::Rect::new(0, 0, 40, CARD_H));
    let area = buf.area;

    draw_card(
        &mut buf,
        area,
        &card,
        Look {
            cursor: Cursor::Off,
            here: false,
            age: false,
            tags: &[],
            mark: None,
            inset: 2,
        },
        0,
    );
    let text: String = (0..CARD_H)
        .flat_map(|y| (0..40).map(move |x| (x, y)))
        .map(|cell| buf[cell].symbol().to_string())
        .collect();

    assert!(text.contains("? blocked") && !text.contains("working"), "{text}");
}

/// The projects of a thread: own line below the title, above the status line; 0 side borders.
#[test]
fn a_card_shows_its_projects_below_the_title() {
    let base = card("t", "open", 0);
    let card = Card {
        projects: vec!["bug-fixes".into(), "ux".into()],
        agents: crate::domain::thread_card::AgentActivity { live: 1, ..base.agents },
        ..base
    };
    let height = card_h(&card, false);

    assert_eq!(height, CARD_H + 1);

    let mut buf = ratatui::buffer::Buffer::empty(ratatui::layout::Rect::new(0, 0, 40, height));
    let area = buf.area;

    draw_card(
        &mut buf,
        area,
        &card,
        Look {
            cursor: Cursor::Off,
            here: false,
            age: false,
            tags: &[],
            mark: None,
            inset: 2,
        },
        0,
    );
    let row = |y: u16| (0..40).map(|x| buf[(x, y)].symbol().to_string()).collect::<String>();

    assert!(row(1).contains('t') && !row(1).contains("bug-fixes"), "{}", row(1));
    assert!(
        row(2).contains("bug-fixes · ux") && !row(2).contains("idle"),
        "{}",
        row(2)
    );
    assert!(row(3).contains("◦ idle") && !row(3).contains("bug-fixes"), "{}", row(3));
    assert!(!row(height - 1).contains("bug-fixes"), "{}", row(height - 1));
}

/// A monitor or background command runs, 0 turn: `monitoring…`, not `idle` or `working…`.
#[test]
fn a_card_with_a_running_monitor_shows_monitoring() {
    let base = card("t", "open", 0);
    let card = Card {
        agents: crate::domain::thread_card::AgentActivity {
            busy: true,
            monitoring: true,
            live: 1,
            ..base.agents
        },
        ..base
    };
    let mut buf = ratatui::buffer::Buffer::empty(ratatui::layout::Rect::new(0, 0, 40, CARD_H));
    let area = buf.area;

    draw_card(
        &mut buf,
        area,
        &card,
        Look {
            cursor: Cursor::Off,
            here: false,
            age: false,
            tags: &[],
            mark: None,
            inset: 2,
        },
        0,
    );
    let text: String = (0..CARD_H)
        .flat_map(|y| (0..40).map(move |x| (x, y)))
        .map(|cell| buf[cell].symbol().to_string())
        .collect();

    assert!(
        text.contains("monitoring…") && !text.contains("idle") && !text.contains("working"),
        "{text}"
    );
}

/// An unsent message in the thread's prompt: the row says so (right of its title).
#[test]
fn a_card_with_an_unsent_prompt_shows_it() {
    let id = "drafttest-0000";
    let dir = crate::engine::store::thread_dir(id);
    let _ = std::fs::remove_dir_all(&dir);

    std::fs::create_dir_all(&dir).unwrap();

    assert!(!has_draft(id));

    crate::domain::drafts::save_prompt_draft(id, "   ");

    assert!(!has_draft(id), "only spaces: 0 message");

    crate::domain::drafts::save_prompt_draft(id, "fix the deploy");

    assert!(has_draft(id));

    let base = card(id, "open", 0);
    let card = Card {
        draft: true,
        agents: crate::domain::thread_card::AgentActivity { live: 1, ..base.agents },
        ..base
    };
    let mut buf = ratatui::buffer::Buffer::empty(ratatui::layout::Rect::new(0, 0, 40, CARD_H));
    let area = buf.area;

    draw_card(
        &mut buf,
        area,
        &card,
        Look {
            cursor: Cursor::Off,
            here: false,
            age: false,
            tags: &[],
            mark: None,
            inset: 2,
        },
        0,
    );
    let row = |y: u16| (0..40).map(|x| buf[(x, y)].symbol().to_string()).collect::<String>();

    assert!(row(1).trim_end().ends_with("✎ unsent"), "{}", row(1));
    assert!(row(0).trim().is_empty(), "0 rule above the title: {}", row(0));

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn filter_matches_title_and_branch() {
    let mut cards = vec![card("x", "open", 1), card("y", "open", 2)];

    cards[0].title = "fix the deploy".into();
    cards[1].branch = "task/menu".into();

    assert_eq!(filter(&cards, ""), [0, 1]);
    assert_eq!(filter(&cards, "deploy"), [0]);
    assert_eq!(filter(&cards, "menu"), [1]);
}

/// What the ended agents left running: on the status line, archive ends it.
#[test]
fn a_card_names_the_processes_its_ended_agents_left() {
    let card = Card {
        leftover: 2,
        ..card("t", "open", 0)
    };
    let mut buf = ratatui::buffer::Buffer::empty(ratatui::layout::Rect::new(0, 0, 50, CARD_H));
    let area = buf.area;
    let look = Look {
        cursor: Cursor::Off,
        here: false,
        age: false,
        tags: &[],
        mark: None,
        inset: 2,
    };

    draw_card(&mut buf, area, &card, look, 0);
    let text: String = (0..CARD_H)
        .flat_map(|y| (0..50).map(move |x| (x, y)))
        .map(|cell| buf[cell].symbol().to_string())
        .collect();

    assert!(text.contains("◦ ended · 2 processes left"), "{text}");
}

#[test]
fn the_cursor_on_the_row_in_view_keeps_the_row_at_its_full_width() {
    let mut buf = ratatui::buffer::Buffer::empty(ratatui::layout::Rect::new(0, 0, 40, CARD_H));
    let area = buf.area;
    let look = Look {
        cursor: Cursor::On,
        here: true,
        age: false,
        tags: &[],
        mark: None,
        inset: 2,
    };

    draw_card(&mut buf, area, &card("t", "open", 0), look, 0);

    for y in 1..CARD_H {
        assert_eq!(buf[(0, y)].symbol(), " ");
        assert_eq!(buf[(0, y)].bg, theme::pal().accent);
    }
}

/// The cursor moved off the row in view: that row on the accent's tint, 0 bar.
#[test]
fn the_row_in_view_is_tinted_while_the_cursor_is_elsewhere() {
    let mut buf = ratatui::buffer::Buffer::empty(ratatui::layout::Rect::new(0, 0, 40, CARD_H));
    let area = buf.area;
    let look = Look {
        cursor: Cursor::Elsewhere,
        here: true,
        age: false,
        tags: &[],
        mark: None,
        inset: 2,
    };

    draw_card(&mut buf, area, &card("t", "open", 0), look, 0);

    let tint = theme::tint(theme::pal().accent, theme::pal().surface0, 0.28);

    for y in 1..CARD_H {
        assert_eq!(buf[(0, y)].symbol(), " ");
        assert_eq!(buf[(0, y)].bg, tint);
        assert_eq!(buf[(1, y)].bg, tint);
    }
}

/// Landed work with a step to review: `shipped`, never `step to review`. The tags: own line below
/// the status line; the row above the title stays empty.
#[test]
fn a_landed_card_shows_shipped_and_its_tags_below_the_status() {
    let base = card("t", "open", 0);
    let card = Card {
        land: Some(crate::domain::landed::Land::Landed),
        completion: crate::domain::thread_card::Completion {
            review: true,
            ..base.completion
        },
        ..base
    };
    let tags = [Span::raw("✗ ci failed")];
    let height = card_h(&card, true);
    let mut buf = ratatui::buffer::Buffer::empty(ratatui::layout::Rect::new(0, 0, 40, height));
    let area = buf.area;

    draw_card(
        &mut buf,
        area,
        &card,
        Look {
            cursor: Cursor::Off,
            here: false,
            age: false,
            tags: &tags,
            mark: None,
            inset: 2,
        },
        0,
    );
    let row = |y: u16| (0..40).map(|x| buf[(x, y)].symbol().to_string()).collect::<String>();

    assert_eq!(height, CARD_H + 1);
    assert!(row(0).trim().is_empty(), "{}", row(0));
    assert!(
        row(2).contains("⇲ shipped") && !row(2).contains("step to review"),
        "{}",
        row(2)
    );
    assert!(row(3).contains("✗ ci failed"), "{}", row(3));
}

#[test]
fn the_select_mark_sits_on_the_title_row_and_the_title_gives_way() {
    let card = card("a title of more columns than the row holds", "open", 0);
    let mut buf = ratatui::buffer::Buffer::empty(ratatui::layout::Rect::new(0, 0, 24, CARD_H));
    let area = buf.area;

    draw_card(
        &mut buf,
        area,
        &card,
        Look {
            cursor: Cursor::Off,
            here: false,
            age: false,
            tags: &[],
            mark: Some(true),
            inset: 2,
        },
        0,
    );
    let row = |y: u16| (0..24).map(|x| buf[(x, y)].symbol().to_string()).collect::<String>();

    assert!(row(0).trim().is_empty(), "{}", row(0));
    assert!(row(1).starts_with("  ◼ a title"), "{}", row(1));
    assert!(row(1).trim_end().ends_with('…'), "{}", row(1));
}

/// The owner's mark: the status line names it, over the git state.
#[test]
fn a_marked_card_shows_the_owners_status() {
    use crate::engine::store::{Mark, MarkState};

    let status = |state, land| {
        let card = Card {
            land: Some(land),
            mark: Some(Mark { state, at: 1 }),
            ..card("t", "open", 0)
        };

        card_status(&card, 0)
            .iter()
            .map(|span| span.content.to_string())
            .collect::<String>()
    };

    assert_eq!(
        status(MarkState::Open, crate::domain::landed::Land::Landed),
        "◇ open · marked"
    );
    assert_eq!(
        status(MarkState::Shipped, crate::domain::landed::Land::Dirty(2)),
        "⇲ shipped · marked"
    );
}
