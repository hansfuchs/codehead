use ratatui::crossterm::event::KeyModifiers;

use super::filters::{Filters, Line, Scope, Space, StateTab};
use super::*;
use crate::infra::gh::PrRef;
use crate::ui::date_picker::Day;

pub(super) fn entry(repo: &str, number: u64, updated: u64, state: State) -> Entry {
    Entry {
        item: Item {
            pr: PrRef::new(repo, number),
            title: format!("pr {number}"),
            state,
            updated,
            head: format!("b{number}"),
            author: "me".into(),
            ..Item::default()
        },
        thread: None,
    }
}

fn by(mut entry: Entry, author: &str) -> Entry {
    entry.item.author = author.into();
    entry
}

/// The viewer `me` in the org `acme`: PRs of their account, the org, a repo of others.
pub(super) fn crew() -> PrList {
    let mut review = by(entry("acme/api", 3, 30, State::Open), "ann");
    let mut assigned = by(entry("acme/web", 4, 40, State::Open), "bob");
    let mut mentioned = by(entry("other/lib", 6, 60, State::Open), "cat");

    review.item.requested = vec!["me".into()];
    assigned.item.assignees = vec!["Me".into()];
    mentioned.item.involved = true;

    let mut list = PrList::with(vec![
        entry("me/dots", 1, 10, State::Open),
        entry("acme/api", 2, 20, State::Open),
        review,
        assigned,
        by(entry("acme/api", 5, 50, State::Open), "ann"),
        mentioned,
    ]);

    list.meta.orgs = vec!["acme".into()];

    list
}

pub(super) fn numbers(list: &PrList) -> Vec<u64> {
    list.shown()
        .into_iter()
        .map(|i| list.entries[i].item.pr.number)
        .collect()
}

fn labels(list: &PrList, line: Line) -> Vec<String> {
    list.bar
        .picked
        .choices(line, &list.entries, &list.meta)
        .into_iter()
        .map(|(label, _)| label)
        .collect()
}

pub(super) fn draw(list: &mut PrList, width: u16, height: u16) -> Vec<String> {
    let backend = ratatui::backend::TestBackend::new(width, height);
    let mut term = ratatui::Terminal::new(backend).unwrap();

    term.draw(|frame| list.draw(frame, frame.area(), true)).unwrap();
    let buf = term.backend().buffer().clone();

    (0..height)
        .map(|y| (0..width).map(|x| buf[(x, y)].symbol().to_string()).collect::<String>())
        .collect()
}

fn press(list: &mut PrList, code: KeyCode) -> Pick {
    list.key(KeyEvent::new(code, KeyModifiers::NONE))
}

fn click(list: &mut PrList, rect: Rect) -> Pick {
    list.mouse(MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column: rect.x + 1,
        row: rect.y,
        modifiers: KeyModifiers::NONE,
    })
}

#[test]
fn the_list_is_flat_with_the_latest_activity_first() {
    let mut list = PrList::with(vec![
        entry("me/x", 1, 10, State::Open),
        entry("me/y", 2, 30, State::Merged),
        entry("me/x", 3, 20, State::Closed),
        entry("me/y", 4, 5, State::Draft),
    ]);

    list.bar.picked.state = StateTab::All;

    assert_eq!(numbers(&list), vec![2, 3, 1, 4]);
}

#[test]
fn the_state_filter_and_enter() {
    let mut list = PrList::with(vec![
        entry("me/x", 1, 10, State::Open),
        entry("me/x", 2, 20, State::Merged),
        entry("me/x", 3, 30, State::Draft),
    ]);

    // in the PR rows ←→ walk the state line: open (drafts too), merged, closed, all
    assert_eq!(numbers(&list), vec![3, 1], "open: drafts too");

    press(&mut list, KeyCode::Right);

    assert_eq!(numbers(&list), vec![2]);

    press(&mut list, KeyCode::Left);
    press(&mut list, KeyCode::Left);

    assert_eq!(numbers(&list).len(), 3, "all");

    press(&mut list, KeyCode::Right);

    assert_eq!(press(&mut list, KeyCode::Down), Pick::None);
    assert_eq!(
        press(&mut list, KeyCode::Enter),
        Pick::Open(Box::new(list.entries[0].clone()))
    );
}

#[test]
fn the_scopes_keep_mine_assigned_review_involved_all() {
    let mut list = crew();

    list.bar.picked.space = Space::All;

    let mut of = |scope: Scope| {
        list.bar.picked.scope = scope;
        numbers(&list)
    };

    assert_eq!(of(Scope::Mine), vec![2, 1]);
    assert_eq!(of(Scope::Assigned), vec![4], "a login matches in every case");
    assert_eq!(of(Scope::Review), vec![3]);
    assert_eq!(of(Scope::Involves), vec![6, 4, 3, 2, 1]);
    assert_eq!(of(Scope::All), vec![6, 5, 4, 3, 2, 1]);
    assert_eq!(
        labels(&list, Line::Scope),
        ["mine", "assigned to me", "review requested", "involves me", "all"]
    );
}

#[test]
fn the_spaces_are_personal_then_the_orgs_then_other_and_all() {
    let mut list = crew();

    list.bar.picked.scope = Scope::All;

    assert_eq!(labels(&list, Line::Space), ["personal", "acme", "other", "all"]);
    assert_eq!(numbers(&list), vec![1], "personal: the viewer's account");

    list.bar.picked.space = Space::Org("acme".into());

    assert_eq!(numbers(&list), vec![5, 4, 3, 2]);

    list.bar.picked.space = Space::Other;

    assert_eq!(numbers(&list), vec![6]);
}

#[test]
fn the_repos_follow_the_space_and_the_authors_follow_the_repo() {
    let mut list = crew();

    list.bar.picked.scope = Scope::All;
    list.bar.picked.space = Space::Org("acme".into());

    // the repo with the latest activity first, 0 owner in a space of 1 owner; a repo with 0 PRs
    // never shows
    assert_eq!(labels(&list, Line::Repo), ["all", "api 3", "web 1"]);
    assert_eq!(labels(&list, Line::Author), ["all", "ann 2", "bob 1", "me 1"]);

    list.bar.picked.repo = Some("acme/web".into());

    assert_eq!(labels(&list, Line::Author), ["all", "bob 1"]);
    assert_eq!(numbers(&list), vec![4]);

    list.bar.picked.space = Space::All;
    list.bar.picked.repo = None;

    assert_eq!(
        labels(&list, Line::Repo),
        ["all", "other/lib 1", "acme/api 3", "acme/web 1", "me/dots 1"]
    );
}

#[test]
fn keys_walk_the_filter_lines_and_a_new_space_drops_the_repo_pick() {
    let mut list = crew();

    // ↑ on the 1st PR: the last filter line (updated); ↑↑↑↑↑: the 1st line (space)
    press(&mut list, KeyCode::Up);

    assert_eq!(list.bar.line, Some(5));

    press(&mut list, KeyCode::Up);
    press(&mut list, KeyCode::Up);
    press(&mut list, KeyCode::Right);

    assert_eq!(list.bar.picked.repo, Some("me/dots".into()), "the repo line");

    for _ in 0..3 {
        press(&mut list, KeyCode::Up);
    }

    assert!(list.at_top());

    press(&mut list, KeyCode::Up);

    assert!(list.at_top(), "the 1st line: ↑ stays (the host takes it)");

    press(&mut list, KeyCode::Right);

    assert_eq!(
        list.bar.picked,
        Filters {
            space: Space::Org("acme".into()),
            ..Filters::default()
        },
        "a new space: the repo pick is gone"
    );

    for _ in 0..6 {
        press(&mut list, KeyCode::Down);
    }

    assert_eq!(list.bar.line, None, "↓ on the last line: the PR rows");
    assert_eq!(
        press(&mut list, KeyCode::Enter),
        Pick::Open(Box::new(list.entries[1].clone()))
    );
}

#[test]
fn the_filter_lines_and_the_rows_draw_and_take_clicks() {
    let mut list = crew();

    list.bar.picked.scope = Scope::All;
    list.bar.picked.space = Space::Org("acme".into());
    list.entries[2].item.review = "APPROVED".into();
    let rows = draw(&mut list, 100, 14);

    assert!(rows[0].starts_with(" pull requests · 4 "), "{}", rows[0]);
    assert!(
        rows[1].starts_with(" owner       personal   acme   other   all"),
        "{}",
        rows[1]
    );
    assert!(rows[2].starts_with(" scope       mine   assigned to me   review requested"));
    assert!(rows[3].starts_with(" state       open   merged   closed   all"));
    assert!(rows[4].starts_with(" repo        all   api 3   web 1"), "{}", rows[4]);
    assert!(
        rows[5].starts_with(" author      all   ann 2   bob 1   me 1"),
        "{}",
        rows[5]
    );
    assert_eq!(rows[6].trim_end(), " updated     from  any   to  any");
    assert_eq!(rows[7].trim(), "");
    assert!(rows[8].starts_with(" ● api  #5     pr 5"), "{}", rows[8]);
    assert!(rows[10].contains("ann  ✓"), "the review: {}", rows[10]);

    // a click on a choice picks it, its line has the keys
    let web = list.bar.rect_of(Line::Repo, 2).unwrap();

    click(&mut list, web);

    assert_eq!(list.bar.picked.repo, Some("acme/web".into()));
    assert_eq!(list.bar.line, Some(3));

    let rows = draw(&mut list, 100, 14);

    assert!(rows[0].starts_with(" pull requests · 1 "));
    assert!(!rows[0].contains("SSO"));

    // an org the token has 0 access to: the head names it
    list.meta.blocked = vec!["locked".into()];

    assert!(draw(&mut list, 120, 14)[0].contains("0 access (SSO): locked · gh auth refresh"));

    // a click on a PR row: the rows have the keys; a click on the current row opens it
    let (row, _) = list.rows[0];

    assert_eq!(click(&mut list, row), Pick::None);
    assert_eq!(list.bar.line, None);
    assert_eq!(click(&mut list, row), Pick::Open(Box::new(list.entries[3].clone())));
}

#[test]
fn the_provider_line_shows_with_2_providers_only() {
    let mut list = crew();
    let mut gitlab = entry("me/infra", 9, 90, State::Open);

    gitlab.item.provider = Provider::GitLab;
    gitlab.item.url = "https://gitlab.com/me/infra/-/merge_requests/9".into();
    list.entries.push(gitlab);

    assert!(!draw(&mut list, 100, 14).iter().any(|row| row.starts_with(" provider")));
    assert_eq!(numbers(&list), vec![9, 1]);

    list.meta.both = true;
    let rows = draw(&mut list, 100, 14);

    assert!(rows[1].starts_with(" provider    all   GitHub   GitLab"), "{}", rows[1]);

    let github = list.bar.rect_of(Line::Provider, 1).unwrap();

    click(&mut list, github);

    assert_eq!(numbers(&list), vec![1]);

    // the PR view reads GitHub: a merge request of GitLab opens in the browser
    list.bar.picked.provider = Some(Provider::GitLab);
    list.bar.line = None;

    assert!(matches!(press(&mut list, KeyCode::Enter), Pick::Toast(toast) if toast.starts_with("GitLab")));
}

#[test]
fn the_sidebar_names_the_orgs_with_0_access_on_a_row_of_their_own() {
    let mut list = crew();

    list.meta.blocked = vec!["acme-corp".into()];
    list.narrow = true;
    let rows = draw(&mut list, 52, 20);

    // the head, the notice, the filter lines 1 column in, 1 blank, 2 rows per PR
    assert!(rows[0].starts_with(" pull requests · 1 "), "{:?}", rows[0]);
    assert_eq!(rows[1].trim_end(), " 0 access (SSO): acme-corp · gh auth refresh");
    assert!(rows[2].starts_with(" owner       personal "), "{:?}", rows[2]);
    assert!(rows[7].starts_with(" updated     from  any   to  any"), "{:?}", rows[7]);
    assert!(rows[9].starts_with(" ● pr 1"), "{rows:#?}");
    assert!(rows[10].starts_with("   dots #1 · me"), "{rows:#?}");

    // the wide list: the notice in the head
    list.narrow = false;
    let rows = draw(&mut list, 120, 20);

    assert!(
        rows[0].contains("enter: open · 0 access (SSO): acme-corp · gh auth refresh"),
        "{:?}",
        rows[0]
    );
    assert!(rows[1].starts_with(" owner       personal "), "{:?}", rows[1]);
}

#[test]
fn the_age_of_a_pr_is_short() {
    let now = 40_000_000;
    let of = |secs: u64| drawing::ago(now - secs, now);

    assert_eq!(
        [of(5), of(300), of(7_200), of(259_200), of(7_776_000), of(34_000_000)],
        ["now", "5m", "2h", "3d", "3mo", "1y"]
    );
    assert_eq!(drawing::ago(0, now), "?");
}

/// `CODEHEAD_GH_LIVE=1` cargo test `live_prlist` -- --ignored --nocapture
#[test]
#[ignore = "live GitHub access; explicit run required"]
fn live_prlist_draws() {
    let (entries, meta) = load(&|_| {}, None).unwrap();

    assert_ne!(entries.len(), 0);

    let mut list = PrList::with(entries);

    list.meta = meta;
    println!("{}", draw(&mut list, 140, 24).join("\n"));
}

const DAY: u64 = 86_400;
const START: u64 = 1_700_000_000;

/// 3 PRs of `me`, 10 days apart: #1 the oldest, #3 the latest.
fn decade() -> PrList {
    PrList::with(vec![
        entry("me/dots", 1, START, State::Open),
        entry("me/dots", 2, START + 10 * DAY, State::Open),
        entry("me/dots", 3, START + 20 * DAY, State::Open),
    ])
}

#[test]
fn the_window_keeps_the_prs_between_its_2_days() {
    let mut list = decade();
    let middle = Day::of(START + 10 * DAY);

    list.bar.picked.from = Some(middle);

    assert_eq!(numbers(&list), [3, 2], "from: the day counts");

    list.bar.picked.to = Some(middle);

    assert_eq!(numbers(&list), [2]);

    list.bar.picked.from = None;

    assert_eq!(numbers(&list), [2, 1], "to: the day counts");

    // a window that ends before it starts: 1 day, the picked one
    let mut picked = Filters {
        from: Some(Day::of(START + 20 * DAY)),
        ..Filters::default()
    };

    picked.set_day(1, Some(Day::of(START)));

    assert_eq!((picked.from, picked.to), (Some(Day::of(START)), Some(Day::of(START))));
}

#[test]
fn enter_on_a_date_field_opens_the_picker_and_its_keys_set_the_day() {
    let mut list = decade();
    let middle = Day::of(START + 10 * DAY);

    list.bar.picked.from = Some(middle);
    list.cursor = 1;

    // ↑ on the 1st PR: the line `updated`, its field `from`; enter: the picker on the field's day
    press(&mut list, KeyCode::Home);
    press(&mut list, KeyCode::Up);
    press(&mut list, KeyCode::Enter);

    assert!(list.picking());

    let rows = draw(&mut list, 100, 24);
    let line = rows.iter().position(|row| row.contains("updated     from")).unwrap();

    assert!(rows[line + 1].contains("┌ updated from "), "{rows:#?}");
    assert!(rows[line + 3].contains("Mo Tu We Th Fr Sa Su"), "{rows:#?}");

    // ↑↑: 2 weeks back, enter: the day is the field's, the picker is gone
    press(&mut list, KeyCode::Up);
    press(&mut list, KeyCode::Up);

    assert_eq!(press(&mut list, KeyCode::Enter), Pick::None);
    assert!(!list.picking());
    assert_eq!(list.bar.picked.from, Some(middle.plus_days(-14)));
    assert_eq!(numbers(&list), [3, 2, 1]);
    assert!(draw(&mut list, 100, 24)[line].contains(&format!("from  {}   to  any", middle.plus_days(-14).label())));

    // →: the field `to`; esc closes the picker, the field keeps 0 day
    press(&mut list, KeyCode::Right);
    press(&mut list, KeyCode::Enter);

    assert!(list.picking());

    press(&mut list, KeyCode::Esc);

    assert!(!list.picking());
    assert_eq!(list.bar.picked.to, None);

    // ←: `from` again; backspace: 0 day
    press(&mut list, KeyCode::Left);
    press(&mut list, KeyCode::Backspace);

    assert_eq!(list.bar.picked.from, None);
    assert_eq!(list.bar.line, Some(5), "the line keeps the keys");
}

#[test]
fn a_click_on_a_date_field_opens_the_picker_and_a_click_on_a_day_picks_it() {
    let mut list = decade();
    let middle = Day::of(START + 10 * DAY);

    list.bar.picked.to = Some(middle);
    draw(&mut list, 100, 24);
    let field = list.bar.window.rect_of(1);

    click(&mut list, field);

    assert!(list.picking());
    assert_eq!(list.bar.line, Some(5));

    // the 1st day of the popup's 1st week: before the month's 2nd day
    let rows = draw(&mut list, 100, 24);
    let weekdays = rows.iter().position(|row| row.contains("Mo Tu We")).unwrap();
    let column = rows[weekdays].chars().position(|letter| letter == 'M').unwrap() as u16;

    click(&mut list, Rect::new(column, weekdays as u16 + 1, 1, 1));

    let to = list.bar.picked.to.expect("a day");

    assert!(!list.picking());
    assert!(to < Day { date: 2, ..middle }, "{to:?}");

    // a click beside the popup closes it: the PR under the click stays shut
    let field = list.bar.window.rect_of(0);

    click(&mut list, field);

    assert!(list.picking());

    let (row, _) = list.rows.first().copied().unwrap_or_default();

    assert_eq!(click(&mut list, Rect { x: 90, ..row }), Pick::None);
    assert!(!list.picking());
    assert_eq!(list.bar.picked.from, None);
}

#[test]
fn a_head_without_a_read_has_0_empty_parts() {
    let mut list = crew();

    list.read.at = None;
    let wide = draw(&mut list, 120, 24);

    list.narrow = true;
    let narrow = draw(&mut list, 60, 24);

    assert!(
        !wide[0].contains("·  ·") && wide[0].contains("· r: read again"),
        "{wide:#?}"
    );
    assert_eq!(narrow[0].trim_end(), " pull requests · 1", "{narrow:#?}");
}

#[test]
fn a_click_selects_and_a_2nd_opens_also_in_a_narrow_list() {
    let mut list = crew();

    list.bar.picked.scope = Scope::All;
    list.bar.picked.space = Space::Org("acme".into());
    draw(&mut list, 60, 24);
    let row = list.rows[1].0;

    assert!(matches!(click(&mut list, row), Pick::None));
    assert_eq!(list.cursor, 1);

    assert!(!matches!(click(&mut list, row), Pick::None));
}
