use std::time::{Duration, Instant};

use super::filters::{Filters, Scope, Space, StateTab};
use super::tests::{crew, draw, entry, numbers};
use super::*;

#[test]
fn a_read_on_its_way_shows_a_spinner_and_its_seconds() {
    let mut list = PrList::with(Vec::new());
    let (_tx, rx) = std::sync::mpsc::channel();

    list.read.receiver = Some(rx);
    list.read.at = Instant::now().checked_sub(Duration::from_secs(7));

    let rows = draw(&mut list, 80, 12);

    assert!(rows[0].contains("reading… 7s"), "{}", rows[0]);
    assert!(
        ["◐", "◓", "◑", "◒"].iter().any(|spin| rows[0].contains(spin)),
        "{}",
        rows[0]
    );
    assert!(rows.iter().skip(1).any(|row| row.contains("reading… 7s")), "{rows:#?}");
}

#[test]
fn the_head_names_the_searches_a_read_missed() {
    let mut list = crew();

    list.meta.failed = vec!["gh: HTTP 502".into(), "gh: HTTP 504".into()];

    let rows = draw(&mut list, 120, 12);

    assert!(rows[0].contains("2 searches failed: gh: HTTP 502"), "{}", rows[0]);
}

#[test]
fn each_search_shows_its_prs_before_the_read_ends() {
    let mut list = PrList::with(vec![entry("me/dots", 1, 10, State::Open)]);
    let (tx, rx) = std::sync::mpsc::channel();
    let link = Link {
        id: "t1".into(),
        title: "dots".into(),
        dir: PathBuf::from("/x"),
    };

    list.entries[0].thread = Some(link.clone());
    list.read.receiver = Some(rx);
    tx.send(Message::Part(vec![
        entry("me/dots", 1, 70, State::Merged).item,
        entry("me/dots", 9, 90, State::Open).item,
    ]))
    .unwrap();

    let redraw = list.poll();
    let rows = draw(&mut list, 100, 12);

    assert!(redraw);
    assert!(list.reading(), "the read goes on");
    assert!(rows.iter().any(|row| row.contains("pr 9")), "{rows:#?}");
    assert_eq!(list.entries[0].item.state, State::Merged);
    assert_eq!(list.entries[0].thread, Some(link));

    tx.send(Message::Done(Ok((
        vec![entry("me/dots", 9, 90, State::Open)],
        list.meta.clone(),
    ))))
    .unwrap();

    list.poll();

    assert!(!list.reading());
    assert_eq!(numbers(&list), [9]);
}

#[test]
fn the_filters_shown_get_1_small_search_first() {
    let mine = Filters::default();
    let org = Filters {
        space: Space::Org("acme".into()),
        scope: Scope::All,
        state: StateTab::Merged,
        ..Filters::default()
    };
    let everything = Filters {
        space: Space::All,
        scope: Scope::All,
        ..Filters::default()
    };

    let searched = [mine.search(), org.search(), everything.search()];

    assert_eq!(
        searched,
        [
            Some(("author:@me is:open is:pr sort:updated-desc".to_string(), true)),
            Some(("org:acme is:merged is:pr sort:updated-desc".to_string(), false)),
            None,
        ]
    );
}
