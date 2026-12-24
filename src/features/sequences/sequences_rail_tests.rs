use super::*;

fn text(buf: &Buffer, area: Rect) -> Vec<String> {
    (area.y..area.bottom())
        .map(|y| {
            (area.x..area.right())
                .map(|x| buf[(x, y)].symbol().to_string())
                .collect::<String>()
                .trim_end()
                .to_string()
        })
        .collect()
}

#[test]
fn nested_arcs_take_their_own_columns() {
    let rows: Vec<Row> = ["a", "b", "c", "d"]
        .iter()
        .map(|title| Row {
            mark: ("○".into(), Style::default()),
            title: title.to_string(),
            ..Default::default()
        })
        .collect();
    let arcs = vec![
        Arc {
            from: 3,
            to: 0,
            label: "outer".into(),
            loops: true,
        },
        Arc {
            from: 2,
            to: 1,
            label: "inner".into(),
            loops: false,
        },
    ];
    let area = Rect::new(0, 0, 40, 4);
    let mut buf = Buffer::empty(area);

    draw(&mut buf, area, &rows, &arcs, Some(1), true, 0);
    let lines = text(&buf, area);

    assert!(lines[0].contains("◀────┐"), "{lines:?}");
    assert!(lines[1].contains("◀─┐  │"), "{lines:?}");
    assert!(lines[2].contains("──┘  │") && lines[2].ends_with("inner"), "{lines:?}");
    assert!(lines[3].contains("─────┘") && lines[3].ends_with("outer"), "{lines:?}");
}

#[test]
fn thorough_draws_its_kinds_and_the_else_arc() {
    let _g = crate::engine::ENV_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let lib = crate::engine::sequences::Library::load(None);
    let nodes = crate::engine::sequences::resolve(lib.sequence("thorough").unwrap(), &lib);
    let builder = crate::features::sequences::rail_rows(&nodes);

    // the thread's sequence box: the same rows without the builder's `one-off`
    let rows: Vec<_> = nodes
        .iter()
        .map(|node| {
            let (mark, style) = crate::features::sequences::sequence_bar::kind_mark(node, ("○", Style::default()));

            crate::features::sequences::sequence_bar::rail_row(node, mark, style)
        })
        .collect();

    let arcs = arcs(&nodes, |id| u32::from(id == "reviewed"));
    let area = Rect::new(0, 0, 64, 5);
    let mut buf = Buffer::empty(area);

    draw(&mut buf, area, &rows, &arcs, None, false, 0);
    let lines = text(&buf, area);
    let drawn = lines.join("\n");

    assert!(lines[2].contains("implement") && lines[2].contains("◀─┐"), "\n{drawn}");
    assert_eq!(
        lines[3].split_whitespace().collect::<Vec<_>>(),
        ["4", "○", "review", "verdict", "│"],
        "\n{drawn}"
    );
    assert!(!drawn.contains("one-off"), "\n{drawn}");
    assert_eq!(builder[3].tags[0].0, "one-off");
    assert!(lines[4].contains("◇ review passed?"), "\n{drawn}");
    assert!(
        lines[4].contains("──┘") && lines[4].ends_with("else · round 1/3"),
        "\n{drawn}"
    );
}

/// A cell goes to the terminal as is: an escape sequence in a repo's sequence would run there.
#[test]
fn a_control_character_in_a_label_is_drawn_blank() {
    let node = crate::engine::sequences::Resolved {
        title: "a\u{1b}]52;c;eA==\u{7}b".into(),
        ..Default::default()
    };

    let row = crate::features::sequences::sequence_bar::rail_row(&node, "○", Style::default());
    let area = Rect::new(0, 0, 40, 1);
    let mut buf = Buffer::empty(area);

    draw(&mut buf, area, &[row], &[], None, false, 0);
    let drawn = text(&buf, area).concat();

    assert!(drawn.contains("]52;c;eA=="), "{drawn:?}");
    assert!(!drawn.chars().any(char::is_control), "{drawn:?}");
}

#[test]
fn a_guest_step_shows_its_agent_as_a_tag() {
    let node = crate::engine::sequences::Resolved {
        title: "review".into(),
        agent: "bob".into(),
        ..Default::default()
    };

    let row = crate::features::sequences::sequence_bar::rail_row(&node, "○", Style::default());

    assert_eq!(row.tags.last().map(|tag| tag.0.as_str()), Some("@bob"));
}

#[test]
fn a_current_guest_verdict_step_keeps_its_agent_color_and_the_else_arc() {
    let _g = crate::engine::ENV_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let lib = crate::engine::sequences::Library::load(None);
    let mut nodes = crate::engine::sequences::resolve(lib.sequence("thorough").unwrap(), &lib);

    nodes[3].agent = "DNA".into();

    // the thread's sequence box: the current step's mark in the accent
    let rows: Vec<_> = nodes
        .iter()
        .enumerate()
        .map(|(i, node)| {
            let (mark, style) = if i == 3 {
                ("▶", theme::accent())
            } else {
                crate::features::sequences::sequence_bar::kind_mark(node, ("○", Style::default()))
            };

            crate::features::sequences::sequence_bar::rail_row(node, mark, style)
        })
        .collect();

    let arcs = arcs(&nodes, |id| u32::from(id == "reviewed"));
    let area = Rect::new(0, 0, 80, 5);
    let mut buf = Buffer::empty(area);

    draw(&mut buf, area, &rows, &arcs, None, false, 0);
    let lines = text(&buf, area);
    let drawn = lines.join("\n");
    let at = |symbol: &str| (0..80).find(|&x| buf[(x, 3)].symbol() == symbol).unwrap();

    assert_eq!(
        lines[3].split_whitespace().collect::<Vec<_>>(),
        ["4", "▶", "review", "verdict", "@DNA", "│"],
        "\n{drawn}"
    );
    assert!(lines[4].ends_with("else · round 1/3"), "\n{drawn}");
    assert_eq!(buf[(at("▶"), 3)].fg, theme::accent().fg.unwrap());
    assert_eq!(buf[(at("r"), 3)].fg, theme::text().fg.unwrap());
    assert_eq!(buf[(at("@"), 3)].fg, crate::domain::agents::color(Some("DNA")));
}

#[test]
fn an_action_and_a_self_skipping_gate_draw_their_marks_and_tags() {
    let sequence = crate::engine::sequences::parse_sequence(
        "ship",
        "name = \"ship\"\n[[step]]\ntext = \"build it\"\n[[step]]\nid = \"checks\"\nrun = \"checks\"\n[[step]]\nask = \"look before the PR?\"\nskip_when = { checks = \"passed\" }\n[[step]]\ndo = \"draft-pr\"\n",
    )
    .unwrap();
    let nodes = crate::engine::sequences::resolve(&sequence, &crate::engine::sequences::Library::default());

    let rows: Vec<_> = nodes
        .iter()
        .map(|node| {
            let (mark, style) = crate::features::sequences::sequence_bar::kind_mark(node, ("○", Style::default()));

            crate::features::sequences::sequence_bar::rail_row(node, mark, style)
        })
        .collect();

    let area = Rect::new(0, 0, 60, 4);
    let mut buf = Buffer::empty(area);

    draw(&mut buf, area, &rows, &arcs(&nodes, |_| 0), None, false, 0);
    let lines = text(&buf, area);
    let drawn = lines.join("\n");

    assert_eq!(
        lines[2].trim(),
        "3 ■ look before the PR?  skips when checks passed",
        "\n{drawn}"
    );
    assert_eq!(lines[3].trim(), "4 ↑ open a draft PR", "\n{drawn}");
    assert_eq!(
        buf[(u16::try_from(lines[3].find('↑').unwrap()).unwrap(), 3)].fg,
        theme::muted().fg.unwrap()
    );
}
