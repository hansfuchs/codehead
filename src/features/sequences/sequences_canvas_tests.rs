use super::*;

const SHIP: &str = r#"name = "ship a fix"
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

fn rows(buf: &Buffer) -> Vec<String> {
    (0..buf.area.height)
        .map(|y| {
            (0..buf.area.width)
                .map(|x| buf[(x, y)].symbol().to_string())
                .collect::<String>()
                .trim_end()
                .to_string()
        })
        .collect()
}

fn ship() -> Vec<Resolved> {
    let sequence = crate::engine::sequences::parse_sequence("ship", SHIP).unwrap();

    crate::engine::sequences::resolve(&sequence, &crate::engine::sequences::Library::default())
}

#[test]
fn every_kind_draws_its_card_with_glyph_who_and_tag() {
    let nodes = ship();
    let area = Rect::new(0, 0, 80, 35);
    let mut buf = Buffer::empty(area);
    let view = View {
        cursor: Some(3),
        focus: true,
        offset: 0,
        errors: &[],
    };

    let hits = draw(&mut buf, area, &nodes, &view);
    let drawn = rows(&buf);
    let all = drawn.join("\n");

    assert_eq!(drawn[0], "▶ start · new thread · /sequence", "\n{all}");
    assert!(drawn[2].starts_with("╭ ◆ agent ─"), "\n{all}");
    assert!(drawn[4].starts_with(&format!("│{}│", " ".repeat(44))), "\n{all}");
    assert!(drawn[7].starts_with("╭ $ check ─"), "\n{all}");
    assert!(drawn[9].starts_with("│ red: back to implement  "), "\n{all}");
    assert!(drawn[12].contains("@DNA") && drawn[14].contains("verdict"), "\n{all}");
    assert!(drawn[17].starts_with("╭ ◇ if / else ─"), "\n{all}");
    assert!(
        drawn[19].contains("checks ✓ + review ✓") && drawn[19].contains("else → implement"),
        "\n{all}"
    );
    assert!(drawn[22].starts_with("╭ ■ gate ─"), "\n{all}");
    assert!(
        drawn[24].contains("your call when red") && drawn[24].contains("skips if checks ✓"),
        "\n{all}"
    );
    assert!(drawn[27].starts_with("╭ ↑ action ─"), "\n{all}");
    assert!(drawn[29].starts_with("│ pushes the branch first  "), "\n{all}");
    assert_eq!(hits.len(), 6);
    assert_eq!(hits[3].0.y, 17);
}

#[test]
fn the_else_arc_runs_dashed_and_muted_and_takes_the_accent_on_the_cursor_card() {
    let nodes = ship();
    let area = Rect::new(0, 0, 80, 35);
    let mut buf = Buffer::empty(area);
    let mut view = View {
        cursor: Some(1),
        focus: true,
        offset: 0,
        errors: &[],
    };

    draw(&mut buf, area, &nodes, &view);
    let drawn = rows(&buf);
    let all = drawn.join("\n");

    assert!(drawn[3].contains("│◀┄┐"), "\n{all}");
    assert!(drawn[11].contains("┆"), "\n{all}");
    assert!(drawn[19].contains("│┄┄┘ else · max 3"), "\n{all}");
    assert_eq!(buf[(46, 3)].fg, theme::pal().subtext0);

    view.cursor = Some(3);
    draw(&mut buf, area, &nodes, &view);

    assert_eq!(buf[(46, 3)].fg, theme::pal().accent);
}

#[test]
fn the_cursor_card_takes_the_accent_an_error_red_and_only_other_kinds_a_hue() {
    let nodes = ship();
    let area = Rect::new(0, 0, 80, 35);
    let mut buf = Buffer::empty(area);
    let view = View {
        cursor: Some(0),
        focus: true,
        offset: 0,
        errors: &[5],
    };

    draw(&mut buf, area, &nodes, &view);

    assert_eq!(buf[(0, 2)].fg, theme::pal().accent);
    assert_eq!(buf[(0, 7)].fg, theme::line().fg.unwrap());
    assert_eq!(buf[(0, 27)].fg, theme::pal().error());
    assert_eq!(buf[(2, 7)].fg, theme::pal().green);
    assert_eq!(buf[(2, 12)].fg, theme::pal().text);
}

#[test]
fn a_scrolled_canvas_drops_the_trigger_and_clamps_arcs_to_its_edge() {
    let nodes = ship();
    let area = Rect::new(0, 0, 80, 10);
    let mut buf = Buffer::empty(area);
    let view = View {
        cursor: Some(4),
        focus: true,
        offset: 4,
        errors: &[],
    };

    let hits = draw(&mut buf, area, &nodes, &view);
    let drawn = rows(&buf);

    assert_eq!(hits.iter().map(|hit| hit.1).collect::<Vec<_>>(), [3, 4]);
    assert!(drawn[2].contains("else · max 3"), "\n{}", drawn.join("\n"));
    assert!(drawn[0].contains("┆"), "\n{}", drawn.join("\n"));
}

#[test]
fn cards_that_do_not_fit_drop_their_connectors_before_the_canvas_scrolls() {
    let nodes = ship();
    let area = Rect::new(0, 0, 80, 25);
    let mut buf = Buffer::empty(area);
    let view = View {
        cursor: None,
        focus: false,
        offset: 0,
        errors: &[],
    };

    let hits = draw(&mut buf, area, &nodes, &view);
    let drawn = rows(&buf);

    assert_eq!(hits.len(), 6, "\n{}", drawn.join("\n"));
    assert_eq!(
        (hits[0].0.y, hits[1].0.y),
        (1, 5),
        "0 connector under the trigger either"
    );
    assert_eq!(slots(25, 6), 7);
}

#[test]
fn cut_cards_say_how_many_lie_below_and_above() {
    let nodes = ship();
    let area = Rect::new(0, 0, 80, 24);
    let mut buf = Buffer::empty(area);
    let mut view = View {
        cursor: None,
        focus: false,
        offset: 0,
        errors: &[],
    };

    let hits = draw(&mut buf, area, &nodes, &view);
    let drawn = rows(&buf);

    assert_eq!(hits.len(), 5, "\n{}", drawn.join("\n"));
    assert_eq!(drawn[23].trim(), "↓ 1 more", "\n{}", drawn.join("\n"));
    assert_eq!(buf[(drawn[23].find('↓').unwrap() as u16, 23)].fg, theme::pal().subtext0);
    assert_eq!(slots(24, 6), 6);

    view.offset = 2;
    let mut buf = Buffer::empty(area);

    draw(&mut buf, area, &nodes, &view);
    let drawn = rows(&buf);

    assert_eq!(drawn[23].trim(), "↑ 1 more", "\n{}", drawn.join("\n"));
}
