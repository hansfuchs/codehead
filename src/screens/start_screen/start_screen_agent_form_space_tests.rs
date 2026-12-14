use super::super::start_screen_tests::{buffer, drawn, key, test_app, type_text};
use super::super::{Act, AgentForm, App, F_HARNESS, F_SPACE, F_SUBSCRIPTION, Modal};
use super::space_profile;
use crate::domain::agents::Agent;
use crate::domain::spaces::Space;
use crate::ui::{space_filter, theme};
use ratatui::crossterm::event::{KeyCode, KeyModifiers};

fn space(id: &str, color: &str, subscriptions: &[&str]) -> Space {
    Space {
        id: id.into(),
        name: id.into(),
        color: color.into(),
        subscriptions: subscriptions.iter().map(|key| (*key).to_string()).collect(),
        ..Space::default()
    }
}

/// The new agent form, `nova` typed: work holds 2 Claude subscriptions, personal 1.
fn new_agent_form() -> App {
    let mut app = test_app();

    app.task_space.spaces = vec![
        space("work", "sky", &["claude@work", "claude@ops"]),
        space("personal", "mauve", &["claude@me"]),
    ];
    space_filter::set_pick(None);
    app.run(Act::NewAgent);
    type_text(&mut app, "nova");

    app
}

fn form(app: &App) -> &AgentForm {
    let Some(Modal::Agent(form)) = &app.overlays.modal else {
        panic!("0 agent form");
    };

    form
}

fn press(app: &mut App, code: KeyCode) {
    key(app, code, KeyModifiers::NONE);
}

#[test]
fn the_space_row_follows_the_name_and_right_picks_the_space_with_an_underline() {
    let mut app = new_agent_form();

    press(&mut app, KeyCode::Down);

    assert_eq!(form(&app).field, F_SPACE);

    let rows = drawn(&mut app, 160, 48);

    assert!(rows.contains("space       ▪ work  ▪ personal  any space"), "{rows}");
    assert!(!rows.contains("login   "), "any space: 0 login row: {rows}");

    press(&mut app, KeyCode::Right);
    let rows = drawn(&mut app, 160, 48);
    let spec = form(&app).spec(&[], None);

    assert_eq!(spec.space.as_deref(), Some("work"));
    assert!(
        rows.contains("login       first of space  claude@work  claude@ops"),
        "{rows}"
    );
    assert!(
        rows.contains("reaches  work · threads of 0 space"),
        "the sidebar: {rows}"
    );
}

#[test]
fn the_subscription_row_shows_with_2_subscriptions_and_writes_the_account() {
    let mut app = new_agent_form();

    press(&mut app, KeyCode::Down);
    press(&mut app, KeyCode::Right);
    press(&mut app, KeyCode::Down);

    assert_eq!(form(&app).field, F_HARNESS);

    press(&mut app, KeyCode::Down);

    assert_eq!(form(&app).field, F_SUBSCRIPTION);

    press(&mut app, KeyCode::Right);
    press(&mut app, KeyCode::Right);
    let rows = drawn(&mut app, 160, 48);
    let spec = form(&app).spec(&[], None);

    assert_eq!(spec.harness, "claude@ops");
    assert!(rows.contains("runs on  work · Claude Code (ops)"), "{rows}");

    // personal holds 1: 0 login row, the account of work leaves
    press(&mut app, KeyCode::Up);
    press(&mut app, KeyCode::Up);
    press(&mut app, KeyCode::Right);
    let rows = drawn(&mut app, 160, 48);

    assert_eq!(form(&app).spec(&[], None).harness, "claude");
    assert!(!rows.contains("login   "), "{rows}");
}

#[test]
fn zero_spaces_draw_no_space_row_and_down_from_the_name_reaches_the_harness() {
    let mut app = new_agent_form();

    app.task_space.spaces.clear();
    app.run(Act::NewAgent);
    press(&mut app, KeyCode::Down);
    let rows = drawn(&mut app, 160, 48);

    assert_eq!(form(&app).field, F_HARNESS);
    assert!(!rows.contains("space     ‹"), "{rows}");
}

#[test]
fn the_profile_runs_on_each_space_and_a_space_with_0_subscription_reads_yellow() {
    let spaces = [space("work", "sky", &["codex@work"]), space("personal", "mauve", &[])];
    let agent = Agent {
        name: "rex".into(),
        harness: "codex".into(),
        ..Agent::default()
    };

    let lines = space_profile(&spaces, &agent);
    let text: Vec<String> = lines.iter().map(ToString::to_string).collect();

    assert_eq!(text[0], "space    any space");
    assert_eq!(text[1], "runs on  work · Codex (work)");
    assert_eq!(text[2], "         personal · 0 codex subscription");
    assert_eq!(lines[2].spans[1].style.fg, Some(theme::pal().yellow));
    assert_eq!(text[3], "reaches  every space");
    assert_eq!(space_profile(&[], &agent), Vec::<ratatui::text::Line>::new());
}

/// The dump's agent form: space work, the keys on its login row.
pub(crate) fn agent_form_on_login(width: u16, height: u16) -> ratatui::buffer::Buffer {
    let mut app = new_agent_form();

    press(&mut app, KeyCode::Down);
    press(&mut app, KeyCode::Right);
    press(&mut app, KeyCode::Down);
    press(&mut app, KeyCode::Down);

    buffer(&mut app, width, height)
}

/// The focused row: 1 bg over the whole row, the chosen value the pill, 0 `‹ ›`.
#[test]
fn the_focused_form_row_is_highlighted_with_its_choice_on_the_pill() {
    let mut app = new_agent_form();

    press(&mut app, KeyCode::Down);
    let screen = buffer(&mut app, 160, 48);
    let rows: Vec<String> = (0..screen.area.height)
        .map(|y| (0..screen.area.width).map(|x| screen[(x, y)].symbol()).collect())
        .collect();
    let y = rows.iter().position(|row| row.contains("space ")).unwrap_or_default();
    let label = rows[y].find("space").unwrap_or_default();
    let any = rows[y].chars().position(|letter| letter == 'y').unwrap_or_default();

    let cell = |x: usize| {
        &screen[(
            u16::try_from(x).unwrap_or_default(),
            u16::try_from(y).unwrap_or_default(),
        )]
    };

    assert!(!rows.iter().any(|row| row.contains('‹')), "0 chevron");
    assert_eq!(cell(label).bg, theme::pal().surface1, "the row bg: {}", rows[y]);
    assert_eq!(cell(any).bg, theme::pal().accent, "any space: the pill: {}", rows[y]);
}
