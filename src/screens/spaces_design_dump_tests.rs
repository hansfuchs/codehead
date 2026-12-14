//! The screens of spaces drawn at 100x30 for a design review: the rows, then the cells of the
//! rows with a space mark, a pill or a state, with their colors. 0 assert: run them by hand,
//! `cargo test --bin codehead dump_ -- --ignored --nocapture --test-threads=1`.

use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::buffer::Buffer;
use ratatui::style::{Color, Modifier, Style};

use crate::domain::spaces::Space;
use crate::domain::thread_card::Card;
use crate::screens::quick_menu::Menu;

const WIDTH: u16 = 100;
const HEIGHT: u16 = 30;

/// Words of a state cell, a login choice or a space row: a row with 1 shows its colors.
const STATES: [&str; 12] = [
    "signed in",
    "expired",
    "renew soon",
    "login",
    "subscription",
    "0 space",
    "sandbox off",
    "found:",
    "+ sign in",
    "any space",
    "first of space",
    "other spaces",
];

/// BUFFER under its head NAME: the rows, then `colors:` with the styled cells of each row
/// that holds a space mark, a pill or a state.
fn print(name: &str, buffer: &Buffer) {
    println!("== {name} ==");

    let rows: Vec<String> = (0..buffer.area.height).map(|y| row_text(buffer, y)).collect();

    for row in &rows {
        println!("{}", row.trim_end());
    }

    println!("colors:");

    for (y, row) in rows.iter().enumerate() {
        let spans = spans(buffer, u16::try_from(y).unwrap_or_default());
        let pill = spans
            .iter()
            .any(|(column, _, _)| is_pill(buffer, *column, u16::try_from(y).unwrap_or_default()));
        let marked = row.contains('▪') || STATES.iter().any(|state| row.contains(state));
        if !(pill || marked) || spans.is_empty() {
            continue;
        }

        let cells: Vec<String> = spans
            .iter()
            .map(|(column, text, style)| format!("{column}:{text}:{}", style_name(*style)))
            .collect();

        println!("  {y:>2} {}", cells.join("  "));
    }

    println!();
}

/// The cell at COLUMN of row Y sits on a pill: a short run of a background of its own, off the
/// screen's edges (a pane's background or a rail runs from an edge or long).
fn is_pill(buffer: &Buffer, column: u16, y: u16) -> bool {
    let inside = buffer[(column, y)].bg;
    let same = |x: u16| buffer[(x, y)].bg == inside;
    let start = (0..column).rev().find(|&x| !same(x)).map_or(0, |x| x + 1);
    let end = (column..buffer.area.width)
        .find(|&x| !same(x))
        .unwrap_or(buffer.area.width);

    inside != Color::Reset && start > 0 && end < buffer.area.width && end - start <= 24
}

fn row_text(buffer: &Buffer, y: u16) -> String {
    (0..buffer.area.width).map(|x| buffer[(x, y)].symbol()).collect()
}

fn cell_style(buffer: &Buffer, x: u16, y: u16) -> Style {
    let cell = &buffer[(x, y)];

    Style::default().fg(cell.fg).bg(cell.bg).add_modifier(cell.modifier)
}

/// The runs of row Y in 1 style, each from a letter on: (column, text, style).
fn spans(buffer: &Buffer, y: u16) -> Vec<(u16, String, Style)> {
    let mut runs: Vec<(u16, String, Style)> = Vec::new();

    for x in 0..buffer.area.width {
        let style = cell_style(buffer, x, y);
        let symbol = buffer[(x, y)].symbol();

        if let Some(run) = runs
            .last_mut()
            .filter(|run| run.2 == style && run.0 + width_of(&run.1) == x)
        {
            run.1.push_str(symbol);
            continue;
        }

        if !symbol.trim().is_empty() {
            runs.push((x, symbol.to_string(), style));
        }
    }

    runs.into_iter()
        .map(|(column, text, style)| (column, text.trim_end().to_string(), style))
        .collect()
}

fn width_of(text: &str) -> u16 {
    u16::try_from(text.chars().count()).unwrap_or_default()
}

/// `fg/bg/mods`: hex or the color's name, `-` for 0 modifier.
fn style_name(style: Style) -> String {
    let mods = style.add_modifier;
    let named: Vec<&str> = [
        (Modifier::BOLD, "bold"),
        (Modifier::UNDERLINED, "underline"),
        (Modifier::ITALIC, "italic"),
        (Modifier::DIM, "dim"),
        (Modifier::REVERSED, "reversed"),
    ]
    .into_iter()
    .filter(|(modifier, _)| mods.contains(*modifier))
    .map(|(_, name)| name)
    .collect();

    let mods = if named.is_empty() {
        "-".to_string()
    } else {
        named.join("+")
    };

    format!(
        "{}/{}/{mods}",
        color_name(style.fg.unwrap_or(Color::Reset)),
        color_name(style.bg.unwrap_or(Color::Reset))
    )
}

fn color_name(color: Color) -> String {
    match color {
        Color::Rgb(red, green, blue) => format!("#{red:02x}{green:02x}{blue:02x}"),
        other => format!("{other:?}"),
    }
}

fn space(id: &str, color: &str) -> Space {
    Space {
        id: id.into(),
        name: id.into(),
        color: color.into(),
        ..Space::default()
    }
}

fn card(id: &str, title: &str, space: Option<&str>) -> Card {
    Card {
        id: id.into(),
        title: title.into(),
        state: "open".into(),
        space: space.map(String::from),
        ..Card::default()
    }
}

#[test]
#[ignore = "a dump for the design review: run by hand"]
fn dump_01_settings_page_work() {
    print(
        "settings › spaces › work (2 subscriptions, claude@old expired)",
        &crate::features::settings::spaces::tests::work_page(WIDTH, HEIGHT),
    );
}

#[test]
#[ignore = "a dump for the design review: run by hand"]
fn dump_02_new_space_form() {
    print(
        "settings › spaces › + new space (named ops)",
        &crate::features::settings::spaces::tests::new_space_form(WIDTH, HEIGHT),
    );
}

#[test]
#[ignore = "a dump for the design review: run by hand"]
fn dump_03_agent_form() {
    print(
        "new agent form: space work, keys on login",
        &crate::screens::start_screen::agent_form_on_login(WIDTH, HEIGHT),
    );
}

#[test]
#[ignore = "a dump for the design review: run by hand"]
fn dump_04_threads_tab() {
    print(
        "threads tab: filter rows, keys on space",
        &crate::screens::start_screen::threads_on_space_row(WIDTH, HEIGHT),
    );
}

#[test]
#[ignore = "a dump for the design review: run by hand"]
fn dump_05_quick_menu() {
    let mut menu = Menu::new(
        Vec::new(),
        Some("t1".into()),
        Vec::new(),
        vec![
            card("t1", "fix the deploy", Some("work")),
            card("t2", "dotfiles", Some("personal")),
            card("t3", "scratch", None),
        ],
    );

    menu.list.spaces = vec![space("work", "sky"), space("personal", "mauve")];
    menu.list.focus = crate::features::thread_list::Focus::Space;
    crate::ui::space_filter::set_pick(None);

    let mut terminal = Terminal::new(TestBackend::new(WIDTH, HEIGHT)).unwrap();

    terminal.draw(|frame| menu.render(frame, frame.area())).unwrap();
    print("ctrl+p: threads, keys on space", terminal.backend().buffer());
}

#[test]
#[ignore = "a dump for the design review: run by hand"]
fn dump_06_new_thread() {
    print(
        "new thread: repo of 0 space",
        &crate::screens::start_screen::new_thread_of_0_space(WIDTH, HEIGHT),
    );
}

#[test]
#[ignore = "a dump for the design review: run by hand"]
fn dump_07_thread_view_bar() {
    print(
        "thread view: bar with the space chip",
        &crate::screens::thread_view::bar_chip(WIDTH, HEIGHT),
    );
}

#[test]
#[ignore = "a dump for the design review: run by hand"]
fn dump_08_chat_ask() {
    print(
        "chat ask: 0 claude subscription in work",
        &crate::screens::thread_view::ask_card(WIDTH, HEIGHT),
    );
}

#[test]
#[ignore = "a dump for the design review: run by hand"]
fn dump_09_sandbox_off() {
    print(
        "sandbox-off card",
        &crate::screens::thread_view::sandbox_off_card(WIDTH, HEIGHT),
    );
}

#[test]
#[ignore = "a dump for the design review: run by hand"]
fn dump_10_wizard_spaces() {
    print(
        "wizard: spaces step",
        &crate::screens::tutorial::wizard::tests::spaces_step(WIDTH, HEIGHT),
    );
}

#[test]
#[ignore = "a dump for the design review: run by hand"]
fn dump_11_agents_any_space() {
    print(
        "agents tab: keys on space, any space picked",
        &crate::screens::start_screen::agents_on_any_space(WIDTH, HEIGHT),
    );
}

#[test]
#[ignore = "a dump for the design review: run by hand"]
fn dump_12_merge_pr_list() {
    print(
        "merge: PR list, keys on space, its owner row under it",
        &crate::screens::merge::pr_list::pr_list_on_space_row(WIDTH, HEIGHT),
    );
}

#[test]
#[ignore = "a dump for the design review: run by hand"]
fn dump_13_agents_space_card() {
    print(
        "agents tab: cursor on wally, an agent of work",
        &crate::screens::start_screen::agents_on_space_card(WIDTH, HEIGHT),
    );
}

#[test]
#[ignore = "a dump for the design review: run by hand"]
fn dump_14_access_panel() {
    let mut work = space("work", "sky");
    let mut personal = space("personal", "mauve");

    work.roots = vec!["/code/acme".into()];
    personal.roots = vec!["/code/dotfiles".into(), "/code/notes".into()];

    let mut panel = crate::ui::access_panel::Panel::with(
        "fix the deploy",
        crate::domain::sandbox_access::Access::default(),
        crate::domain::sandbox_access::Access::default(),
        vec!["/code/acme".into()],
        vec!["/code/site".into(), "/code/tools".into()],
    )
    .with_spaces(Some("work"), &[work, personal], true);
    let mut terminal = Terminal::new(TestBackend::new(WIDTH, HEIGHT)).unwrap();

    terminal.draw(|frame| panel.draw(frame, frame.area())).unwrap();
    print(
        "access panel of a thread of work: other spaces hidden",
        terminal.backend().buffer(),
    );
}

#[test]
#[ignore = "a dump for the design review: run by hand"]
fn dump_15_chat_sidebar() {
    print(
        "thread view of work at 140x40: the chat sidebar with its space row",
        &crate::screens::thread_view::sidebar_space_row(140, 40),
    );
}

#[test]
#[ignore = "a dump for the design review: run by hand"]
fn dump_16_delete_refused() {
    print(
        "settings › spaces rail after d d on work (1 thread)",
        &crate::features::settings::spaces::tests::delete_refused(WIDTH, HEIGHT),
    );
}
