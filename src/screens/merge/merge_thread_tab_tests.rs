use ratatui::crossterm::event::{KeyCode, KeyEvent};

use super::*;
use crate::screens::merge::tests::{pr, with};

/// A thread with PR 12 (`pr()`) and PR 13 of AUTHOR.
fn tab_with(author: &str) -> ThreadTab {
    let mut other = pr();

    other.pr = PrRef::new("acme/platform", 13);
    other.title = "Fix Y".into();
    other.author = author.into();
    other.created = 86_400 * 3;

    let mut merge = with(pr());

    let key = other.pr.clone();

    merge.prs.push(key.clone());
    merge.tabs.entry(key).or_default().pr = Some(other);

    ThreadTab::of(merge)
}

fn draw(tab: &mut ThreadTab, width: u16) -> Vec<String> {
    let backend = ratatui::backend::TestBackend::new(width, 30);
    let mut term = ratatui::Terminal::new(backend).unwrap();

    term.draw(|frame| tab.draw(frame, frame.area(), true)).unwrap();
    let buf = term.backend().buffer().clone();

    (0..30)
        .map(|y| (0..width).map(|x| buf[(x, y)].symbol().to_string()).collect::<String>())
        .collect()
}

fn key(tab: &mut ThreadTab, code: KeyCode) -> Act {
    tab.key(KeyEvent::from(code))
}

#[test]
fn a_wide_pane_shows_the_threads_prs_left_of_the_pr() {
    let mut tab = tab_with("me");

    let rows = draw(&mut tab, 140);

    let side: Vec<&str> = rows
        .iter()
        .map(|row| &row[..row.char_indices().nth(60).unwrap().0])
        .collect();
    let side = side.join("\n");

    assert!(side.contains("pull requests · 2"), "{side}");
    assert!(side.contains("Add X") && side.contains("Fix Y"), "{side}");
    assert!(rows.iter().any(|row| row.contains("Add X #12")), "{rows:#?}");
}

#[test]
fn esc_gives_the_keys_to_the_list_and_enter_opens_its_pr() {
    let mut tab = tab_with("me");

    draw(&mut tab, 140);

    assert!(tab.takes_esc());

    key(&mut tab, KeyCode::Esc);

    assert!(tab.list_keys());
    assert!(!tab.takes_esc(), "esc in the list: the thread view's");

    // the latest PR first: 13, then 12
    key(&mut tab, KeyCode::Home);
    key(&mut tab, KeyCode::Enter);

    assert_eq!(tab.detail.current(), Some(&PrRef::new("acme/platform", 13)));
    assert!(!tab.list_keys());
}

#[test]
fn a_narrow_pane_shows_the_pr_and_esc_the_list_in_its_place() {
    let mut tab = tab_with("me");

    let rows = draw(&mut tab, 110).join("\n");

    assert!(
        rows.contains("Add X #12") && !rows.contains("pull requests · 2"),
        "{rows}"
    );

    key(&mut tab, KeyCode::Esc);
    let rows = draw(&mut tab, 110).join("\n");

    assert!(rows.contains("pull requests · 2") && rows.contains("Fix Y"), "{rows}");

    key(&mut tab, KeyCode::Enter);
    let rows = draw(&mut tab, 110).join("\n");

    assert!(!rows.contains("pull requests · 2"), "{rows}");
}

#[test]
fn the_filter_lines_follow_the_threads_prs() {
    let mut own = tab_with("me");
    let mut mixed = tab_with("ann");

    let own_rows = draw(&mut own, 140).join("\n");
    let mixed_rows = draw(&mut mixed, 140).join("\n");

    // 1 author, 1 repo, 1 state: 0 line for them
    assert!(
        !own_rows.contains("author  ") && !own_rows.contains("repo    "),
        "{own_rows}"
    );
    assert!(
        !own_rows.contains("scope   ") && !own_rows.contains("state   "),
        "{own_rows}"
    );

    // a PR of another author: the author line, the pick on the owner
    assert!(
        mixed_rows.contains("author  ") && mixed_rows.contains("ann 1"),
        "{mixed_rows}"
    );
    assert!(!mixed_rows.contains("scope   "), "{mixed_rows}");
    assert!(mixed_rows.contains("pull requests · 1"), "{mixed_rows}");
}

#[test]
fn a_thread_with_0_own_prs_shows_every_pr() {
    let mut tab = tab_with("ann");

    tab.detail.tabs.values_mut().for_each(|pull| {
        if let Some(pr) = pull.pr.as_mut() {
            pr.author = "ann".into();
        }
    });

    let rows = draw(&mut tab, 140).join("\n");

    assert!(rows.contains("pull requests · 2"), "{rows}");
}

#[test]
fn the_brackets_step_the_rows_of_the_list() {
    let mut tab = tab_with("me");

    draw(&mut tab, 140);

    // 12 is the 2nd row (13 is later): [ goes up to 13, ] back down
    let act = key(&mut tab, KeyCode::Char('['));

    assert_eq!(act, Act::Step(-1));

    tab.step(-1);

    assert_eq!(tab.detail.current(), Some(&PrRef::new("acme/platform", 13)));

    tab.step(-1);
    tab.step(1);

    assert_eq!(tab.detail.current(), Some(&PrRef::new("acme/platform", 12)));
}

#[test]
fn a_pr_the_thread_view_opens_shows_in_the_list() {
    let mut tab = tab_with("ann");

    draw(&mut tab, 140);
    tab.show(&PrRef::new("acme/platform", 13));

    let rows = draw(&mut tab, 140).join("\n");

    assert!(rows.contains("pull requests · 2"), "{rows}");
    assert!(rows.contains("Fix Y #13"), "{rows}");
}

#[test]
fn the_tab_fills_the_list_and_the_prs_text_cap_and_all_columns_for_the_prs_changes() {
    let mut tab = tab_with("me");

    draw(&mut tab, 180);

    // wide: the list (60) + 1 empty column + the text's cap (84) with 1 column left and right
    assert_eq!(tab.width_cap(180), Some(147));

    // 0 room for the sidebar: the PR alone
    assert_eq!(tab.width_cap(120), Some(86));

    let pr = tab.detail.current().cloned().unwrap();

    tab.detail.tabs.entry(pr).or_default().sub = Sub::Changes;

    assert_eq!(tab.width_cap(180), None, "a diff has 0 cap");
}
