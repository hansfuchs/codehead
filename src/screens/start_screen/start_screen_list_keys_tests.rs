//! Every list of the start screen answers the same keys the same way.

use super::*;

#[derive(Clone, Copy, Debug, PartialEq)]
enum List {
    Threads,
    FormAgents,
    AgentsTab,
    Notes,
    Flows,
}

impl List {
    const ALL: [Self; 5] = [
        Self::Threads,
        Self::FormAgents,
        Self::AgentsTab,
        Self::Notes,
        Self::Flows,
    ];

    /// The start screen with the keys on this list, 2 rows at least in it, a task typed.
    fn open(self) -> App {
        let mut app = test_app();

        app.agent_list.agents.push(Agent {
            name: "oro".into(),
            harness: "codex".into(),
            ..Default::default()
        });
        app.thread_list
            .tlist
            .set_cards(vec![card("one", |_| {}), card("two", |_| {})]);
        app.compose.screen = Screen::Compose;
        app.compose.prompt.set_text("a task");

        match self {
            Self::Threads => app.focus_threads_sidebar(),
            Self::FormAgents => app.compose.field = Field::Agents,
            Self::AgentsTab => app.switch_tab(Tab::Agents),
            Self::Notes => app.open_notes(),
            Self::Flows => {
                app.flow_selection.flow_lib = crate::engine::flows::Library::load(None);
                app.compose.field = Field::Agents;
                app.open_flow_menu();
            }
        }

        app.tabs_focus = false;
        drawn(&mut app, 200, 48);

        app
    }

    fn query(self, app: &App) -> String {
        match self {
            Self::Threads => app.thread_list.tlist.query(),
            Self::FormAgents => app.compose.sidebar.agent_filter.clone(),
            Self::AgentsTab => app.agent_list.afilter.clone().unwrap_or_default(),
            Self::Notes => app.note_list.filter.clone().unwrap_or_default(),
            Self::Flows => app
                .flow_selection
                .flow_menu
                .as_ref()
                .map_or_default(|menu| menu.query.clone()),
        }
    }

    fn cursor(self, app: &App) -> usize {
        match self {
            Self::Threads => app.thread_list.tlist.cursor,
            Self::FormAgents => app.compose.pick_cursor,
            Self::AgentsTab => app.agent_list.acursor,
            Self::Notes => app.note_list.cursor,
            Self::Flows => app.flow_selection.flow_menu.as_ref().map_or(0, |menu| menu.cursor),
        }
    }

    /// The actions of the row under the cursor are on screen. The flows have 0 of them.
    fn menu_open(self, app: &App) -> bool {
        match self {
            Self::Threads => app.thread_list.tlist.modal(),
            _ => app.overlays.ctx.is_some(),
        }
    }
}

fn plain(app: &mut App, code: KeyCode) {
    key(app, code, KeyModifiers::NONE);
}

#[test]
fn a_letter_filters_in_every_list_and_does_nothing_else() {
    // each letter that ran an action in one of the lists before
    for list in List::ALL {
        for letter in "aeuosxdcrynfhjklgG".chars() {
            let mut app = list.open();

            plain(&mut app, KeyCode::Char(letter));

            assert_eq!(list.query(&app), letter.to_string(), "{list:?} {letter}");
            assert!(
                !list.menu_open(&app) && app.overlays.modal.is_none(),
                "{list:?} {letter}"
            );
            assert!(
                app.outcome.is_none() && app.compose.prompt.text() == "a task",
                "{list:?} {letter}"
            );

            plain(&mut app, KeyCode::Backspace);

            assert_eq!(list.query(&app), "", "{list:?} {letter}: backspace");
        }
    }
}

#[test]
fn esc_clears_the_filter_of_every_list_before_it_leaves() {
    for list in List::ALL {
        let mut app = list.open();

        plain(&mut app, KeyCode::Char('o'));
        plain(&mut app, KeyCode::Esc);

        assert_eq!(list.query(&app), "", "{list:?}");

        // the list still has the keys
        plain(&mut app, KeyCode::Char('o'));

        assert_eq!(list.query(&app), "o", "{list:?}");
    }
}

#[test]
fn the_arrows_move_in_every_list_also_with_a_filter() {
    for list in List::ALL {
        let mut app = list.open();
        let before = list.cursor(&app);

        plain(&mut app, KeyCode::Down);

        assert_ne!(list.cursor(&app), before, "{list:?}");

        // a letter that 2 rows of the list have
        let letter = if list == List::Flows { 'f' } else { 'e' };
        let mut app = list.open();

        plain(&mut app, KeyCode::Char(letter));
        drawn(&mut app, 200, 48);
        let first = list.cursor(&app);

        plain(&mut app, KeyCode::Down);

        assert_ne!(list.cursor(&app), first, "{list:?} filtered");
        assert_eq!(list.query(&app), letter.to_string(), "{list:?}");
    }
}

#[test]
fn the_actions_of_a_row_are_in_the_menu_of_every_list() {
    for list in List::ALL.into_iter().filter(|list| *list != List::Flows) {
        let mut app = list.open();

        key(&mut app, KeyCode::Char('.'), KeyModifiers::CONTROL);

        assert!(list.menu_open(&app), "{list:?}");

        plain(&mut app, KeyCode::Char('e'));

        assert_eq!(list.query(&app), "", "{list:?}: the letter is the menu's");
    }
}

#[test]
fn ctrl_f_takes_the_prompt_to_the_threads_filter_and_esc_takes_it_back() {
    let mut app = test_app();

    app.thread_list
        .tlist
        .set_cards(vec![card("one", |_| {}), card("two", |_| {})]);
    app.compose.screen = Screen::Compose;
    app.compose.field = Field::Prompt;
    type_text(&mut app, "half a task");
    key(&mut app, KeyCode::Char('f'), KeyModifiers::CONTROL);
    type_text(&mut app, "two");
    let filtered = drawn(&mut app, 200, 48);

    assert!(
        filtered.contains("thread two") && !filtered.contains("thread one"),
        "{filtered}"
    );

    plain(&mut app, KeyCode::Esc);
    plain(&mut app, KeyCode::Esc);
    type_text(&mut app, "!");

    assert_eq!(app.compose.prompt.text(), "half a task!");
}

/// At each width: the devices and the agents stay where they are.
#[test]
fn alt_t_moves_no_field_of_the_form() {
    for width in [100, 125, 150, 168, 169, 200, 240] {
        let mut app = test_app();

        app.compose.screen = Screen::Compose;
        app.compose.field = Field::Prompt;
        drawn(&mut app, width, 48);
        let hidden = app.compose.sidebar.shown();

        key(&mut app, KeyCode::Char('t'), KeyModifiers::ALT);
        drawn(&mut app, width, 48);

        // a narrow window: the threads take the form's place
        if !app.thread_list.sidebar.covers() {
            assert_eq!(app.compose.sidebar.shown(), hidden, "{width} columns");
        }
    }
}
