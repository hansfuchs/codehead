use super::*;
use crate::engine::roster;
use crate::infra::models::Model;
use crate::screens::start_screen::Tab;
use crate::screens::start_screen::start_screen_tests::{buffer, drawn, key, test_app};
use ratatui::crossterm::event::{KeyCode, KeyModifiers, MouseButton, MouseEvent, MouseEventKind};

fn list(models: &[(&str, &str)]) -> Entry {
    Entry {
        at: crate::engine::now_secs(),
        models: models
            .iter()
            .map(|(id, exact)| Model {
                id: (*id).into(),
                exact: (!exact.is_empty()).then(|| (*exact).into()),
                ..Default::default()
            })
            .collect(),
    }
}

fn opus(exact: &str) -> Entry {
    list(&[("default", exact), ("opus", exact)])
}

/// The agents tab with AGENTS (name, model) of claude, each with its file.
fn agents_tab(agents: &[(&str, &str)]) -> App {
    let mut app = test_app();

    app.agent_list.agents = agents
        .iter()
        .map(|(name, model)| Agent {
            name: (*name).into(),
            harness: "claude".into(),
            model: Some((*model).into()),
            ..Default::default()
        })
        .collect();

    for (name, model) in agents {
        roster::save(&roster::Agent {
            name: (*name).into(),
            harness: "claude".into(),
            model: Some((*model).into()),
            ..Default::default()
        })
        .unwrap();
    }

    app.switch_tab(Tab::Agents);
    app.tabs_focus = false;
    app.agent_list.agent_reads = crate::infra::background::Reads::default();

    app
}

fn letter(app: &mut App, letter: char) {
    let modifiers = if letter.is_uppercase() {
        KeyModifiers::SHIFT
    } else {
        KeyModifiers::NONE
    };

    key(app, KeyCode::Char(letter), modifiers);
}

fn named(app: &App, name: &str) -> usize {
    let mut agents = app.agent_list.agents.iter();

    agents.position(|agent| agent.name == name).unwrap()
}

fn toast(app: &App) -> &str {
    app.overlays.toast.as_ref().map_or("", |toast| toast.0.as_str())
}

fn model(name: &str) -> Option<String> {
    roster::get(name).unwrap().model
}

#[test]
fn u_upgrades_the_agent_under_the_cursor() {
    let mut app = agents_tab(&[("uone", "claude-opus-5-5"), ("utwo", "opus")]);

    drawn(&mut app, 120, 40);
    let before = app.agent_list.acards.clone();

    app.models_read("claude", opus("claude-opus-5-6"));
    let out = drawn(&mut app, 120, 40);

    assert!(out.contains("  Opus 5.5 ↑ 5.6"), "{out}");
    assert_eq!(app.agent_list.acards, before, "an offer moves 0 card");
    assert_eq!(out.matches("↑ 5.6").count(), 1, "the alias moved by itself\n{out}");
    assert!(
        out.contains("enter: edit · u: upgrade · x: skip") && !out.contains("U: upgrade all"),
        "{out}"
    );
    assert!(out.contains("Opus 5.5 ↑ Opus 5.6"), "the profile\n{out}");

    letter(&mut app, 'u');

    assert_eq!(model("uone").as_deref(), Some("claude-opus-5-6"));
    assert!(
        toast(&app).starts_with("uone: Opus 5.6 · was Opus 5.5"),
        "{}",
        toast(&app)
    );

    let out = drawn(&mut app, 120, 40);

    assert!(!out.contains("↑ 5.6") && !out.contains("u: upgrade"), "{out}");

    app.overlays.toast = None;

    assert!(
        drawn(&mut app, 120, 40).contains("enter: edit · z: undo"),
        "after the toast"
    );

    letter(&mut app, 'z');

    assert!(toast(&app).starts_with("uone: back on Opus 5.5"), "{}", toast(&app));
}

#[test]
fn shift_u_upgrades_the_agents_shown_and_no_others() {
    let mut app = agents_tab(&[
        ("sone", "claude-opus-5-5"),
        ("stwo", "claude-opus-5-5"),
        ("other", "claude-opus-5-5"),
    ]);

    app.models_read("claude", opus("claude-opus-5-6"));
    app.agent_list.afilter = Some("s".into());
    app.agent_list.afilter_editing = true;
    letter(&mut app, 'U');

    assert_eq!(
        model("sone").as_deref(),
        Some("claude-opus-5-5"),
        "the search takes its letters"
    );

    app.agent_list.afilter = None;
    app.agent_list.afilter_editing = false;
    app.agent_list.acursor = named(&app, "other");
    letter(&mut app, 'x');
    letter(&mut app, 'U');

    assert_eq!(model("sone").as_deref(), Some("claude-opus-5-6"));
    assert_eq!(model("stwo").as_deref(), Some("claude-opus-5-6"));
    assert_eq!(model("other").as_deref(), Some("claude-opus-5-5"));
    assert!(toast(&app).starts_with("sone, stwo upgraded"), "{}", toast(&app));
}

#[test]
fn a_click_on_the_mark_upgrades_and_beside_it_selects() {
    let mut app = agents_tab(&[("cone", "claude-opus-5-5"), ("ctwo", "claude-opus-5-5")]);

    app.models_read("claude", opus("claude-opus-5-6"));
    let drawn = buffer(&mut app, 120, 40);
    let (rect, i) = app.agent_list.upgrade_marks[1];
    let symbols: String = (rect.x..rect.right()).map(|x| drawn[(x, rect.y)].symbol()).collect();

    assert_eq!(symbols, "↑ 5.6", "the rect is the mark");
    assert_eq!(drawn[(rect.x, rect.y)].fg, crate::ui::theme::pal().accent);

    let mut click = |column| {
        app.mouse(MouseEvent {
            kind: MouseEventKind::Down(MouseButton::Left),
            column,
            row: rect.y,
            modifiers: KeyModifiers::NONE,
        });
    };

    click(rect.x - 2);

    assert_eq!(model("ctwo").as_deref(), Some("claude-opus-5-5"));

    click(rect.x);

    assert_eq!(model("ctwo").as_deref(), Some("claude-opus-5-6"));
    assert_eq!(app.agent_list.acursor, i);
}

#[test]
fn an_agent_changed_elsewhere_keeps_that_change() {
    let mut app = agents_tab(&[("eone", "claude-opus-5-5")]);

    app.models_read("claude", opus("claude-opus-5-6"));
    roster::save(&roster::Agent {
        name: "eone".into(),
        harness: "claude".into(),
        model: Some("sonnet".into()),
        ..Default::default()
    })
    .unwrap();

    letter(&mut app, 'u');

    assert_eq!(model("eone").as_deref(), Some("sonnet"));
    assert!(toast(&app).contains("changed meanwhile"), "{}", toast(&app));
}

#[test]
fn one_toast_only_for_a_model_that_concerns_an_agent() {
    let mut app = agents_tab(&[("tone", "claude-opus-5-5"), ("ttwo", "claude-opus-5-5")]);

    app.models_read("claude", opus("claude-opus-5-5"));

    assert_eq!(toast(&app), "", "the 1st list: 0 news");

    app.models_read("claude", opus("claude-opus-5-4"));

    assert_eq!(toast(&app), "", "an older model is 0 news");

    app.models_read("claude", opus("claude-opus-5-5"));
    let mut entry = opus("claude-opus-5-5");

    entry.models.extend(list(&[("saga", "claude-saga-6")]).models);
    app.models_read("claude", entry);

    assert_eq!(toast(&app), "", "0 agents run it");

    app.compose.screen = Screen::Compose;
    app.models_read("claude", opus("claude-opus-5-6"));

    assert_eq!(toast(&app), "new model: Opus 5.6 · upgrade: settings → agents");

    app.overlays.toast = None;
    app.models_read("claude", opus("claude-opus-5-6"));

    assert_eq!(toast(&app), "", "said once");
}

#[test]
fn an_alias_moves_by_itself() {
    let mut app = agents_tab(&[("aone", "opus")]);

    app.models_read("claude", opus("claude-opus-5-5"));
    app.models_read("claude", opus("claude-opus-5-6"));

    assert_eq!(toast(&app), "new model: Opus 5.6");
    assert!(drawn(&mut app, 120, 40).contains("  Opus 5.6"));
    assert_eq!(model("aone").as_deref(), Some("opus"), "the file stays");
}

#[test]
fn the_hourly_check_reads_each_login_once_and_a_failure_is_silent() {
    let mut app = agents_tab(&[("hone", "opus"), ("htwo", "opus")]);

    models::show(
        "claude",
        Entry {
            at: 1,
            ..opus("claude-opus-5-5")
        },
    );
    app.check_models();

    assert_eq!(app.model_catalog.model_reads.pending(), 0, "checked at the start");

    app.model_catalog.checked = None;
    app.check_models();

    assert_eq!(app.model_catalog.model_reads.pending(), 1);

    while app.model_catalog.model_reads.pending() > 0 {
        std::thread::sleep(Duration::from_millis(5));
        app.tick();
    }

    assert_eq!(toast(&app), "");
    assert!(drawn(&mut app, 120, 40).contains("  Opus 5.5"), "the old list stays");
}

#[test]
fn z_undoes_the_last_upgrade_of_every_agent() {
    let mut app = agents_tab(&[("zone", "claude-opus-5-5"), ("ztwo", "claude-opus-5-5")]);

    app.models_read("claude", opus("claude-opus-5-6"));
    letter(&mut app, 'U');

    assert_eq!(model("zone").as_deref(), Some("claude-opus-5-6"));

    letter(&mut app, 'z');

    assert_eq!(model("zone").as_deref(), Some("claude-opus-5-5"));
    assert_eq!(model("ztwo").as_deref(), Some("claude-opus-5-5"));
    assert!(toast(&app).starts_with("zone, ztwo back on the old model"));
    assert_eq!(app.shown_upgrades().len(), 2, "offered again");

    app.overlays.toast = None;
    letter(&mut app, 'z');

    assert_eq!(toast(&app), "", "1 undo");
}

#[test]
fn an_agent_that_fails_stays_in_the_toast_of_the_others() {
    let mut app = agents_tab(&[("fone", "claude-opus-5-5"), ("ftwo", "claude-opus-5-5")]);

    app.models_read("claude", opus("claude-opus-5-6"));
    roster::save(&roster::Agent {
        name: "fone".into(),
        harness: "claude".into(),
        model: Some("sonnet".into()),
        ..Default::default()
    })
    .unwrap();
    letter(&mut app, 'U');

    assert!(
        toast(&app).starts_with("fone: its model changed meanwhile · r: reload · ✓ ftwo: Opus 5.6"),
        "{}",
        toast(&app)
    );
    assert!(app.overlays.toast.as_ref().unwrap().2, "an error");

    let drawn = buffer(&mut app, 140, 40);
    let cells = drawn.content().iter();
    let mut footer = cells.skip_while(|cell| cell.fg != crate::ui::theme::pal().error());

    assert_eq!(
        footer.next().map(ratatui::buffer::Cell::symbol),
        Some("f"),
        "what failed is red"
    );
    assert_eq!(
        footer.find(|cell| cell.symbol() == "✓").map(|cell| cell.fg),
        Some(crate::ui::theme::pal().success()),
        "what worked is not"
    );
}

#[test]
fn x_skips_a_version_until_the_next_one() {
    let mut app = agents_tab(&[("xone", "claude-opus-5-5")]);

    app.models_read("claude", opus("claude-opus-5-6"));
    letter(&mut app, 'x');
    let out = drawn(&mut app, 120, 40);

    assert!(!out.contains("↑ 5.6"), "{out}");
    assert!(
        out.contains("Opus 5.5 ↑ Opus 5.6 · skipped"),
        "the profile keeps it\n{out}"
    );
    assert_eq!(
        roster::get("xone").unwrap().skip_model.as_deref(),
        Some("claude-opus-5-6")
    );

    app.overlays.toast = None;

    assert!(
        drawn(&mut app, 120, 40).contains("u: upgrade · x: offer again"),
        "the way back stays"
    );

    app.models_read("claude", opus("claude-opus-5-7"));

    assert!(drawn(&mut app, 120, 40).contains("Opus 5.5 ↑ 5.7"));

    app.models_read("claude", opus("claude-opus-5-6"));
    letter(&mut app, 'x');

    assert!(drawn(&mut app, 120, 40).contains("Opus 5.5 ↑ 5.6"), "x again: offered");
}
