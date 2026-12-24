use super::*;

#[test]
fn the_prompt_and_update_open_a_new_thread() {
    let mut tab = MergeTab {
        detail: Some(crate::screens::merge::tests::with(crate::screens::merge::tests::pr())),
        ..Default::default()
    };

    // tab (the start screen's focus ring): the PR's prompt
    tab.input_focus = true;

    for character in "fix it".chars() {
        tab.key(KeyEvent::from(KeyCode::Char(character)));
    }

    let out = tab.key(KeyEvent::new(KeyCode::Enter, KeyModifiers::CONTROL));

    assert!(
        matches!(out, Out::Compose(ref text) if text.starts_with("fix it\n\n[codehead: context from the merge tab]")),
        "{out:?}"
    );

    // esc: back to the list
    assert_eq!(tab.key(KeyEvent::from(KeyCode::Esc)), Out::Back);
    assert!(!tab.is_detail());
}

fn entry(number: u64) -> crate::screens::merge::pr_list::Entry {
    crate::screens::merge::pr_list::Entry {
        item: crate::infra::gh::Item {
            pr: PrRef::new("me/app", number),
            title: format!("change {number}"),
            updated: number,
            author: "me".into(),
            ..Default::default()
        },
        thread: None,
    }
}

fn listed() -> MergeTab {
    MergeTab {
        list: PrList::with(vec![entry(1), entry(2)]),
        ..Default::default()
    }
}

fn draw(tab: &mut MergeTab, width: u16) -> Vec<String> {
    let backend = ratatui::backend::TestBackend::new(width, 30);
    let mut term = ratatui::Terminal::new(backend).unwrap();

    term.draw(|frame| tab.draw(frame, frame.area(), true)).unwrap();
    let buf = term.backend().buffer().clone();

    (0..30)
        .map(|y| (0..width).map(|x| buf[(x, y)].symbol().to_string()).collect::<String>())
        .collect()
}

fn click(tab: &mut MergeTab, column: u16, row: u16) -> Out {
    tab.mouse(MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column,
        row,
        modifiers: KeyModifiers::NONE,
    })
}

/// ROW right of the sidebar and its gap.
fn right_of(row: &str) -> String {
    row.chars().skip(61).collect()
}

fn row_of(rows: &[String], text: &str) -> u16 {
    rows.iter().position(|row| row.contains(text)).unwrap() as u16
}

#[test]
fn a_wide_screen_keeps_the_list_left_of_the_open_pr() {
    let mut tab = listed();
    let rows = draw(&mut tab, 160);

    // the latest PR is open right of the list from the start, the list has the keys
    let title = row_of(&rows, "change 2");

    assert!(rows[0].starts_with(" pull requests · 2 "), "{:?}", rows[0]);
    assert!(rows[1].starts_with(" owner       personal "), "{:?}", rows[1]);
    assert!(
        rows[2].starts_with(" scope       mine   assigned   review   involves   all "),
        "{:?}",
        rows[2]
    );
    assert!(rows[usize::from(title) + 1].contains("app #2 · me"), "{rows:#?}");
    assert!(
        rows.iter().any(|row| {
            let right = right_of(row);

            // between the name and the text: the spinner's frame of now
            right.contains("me/app #2: ") && right.contains(" reading…")
        }),
        "{rows:#?}"
    );
    assert_eq!(tab.list.opened, Some(PrRef::new("me/app", 2)));
    assert!(!tab.holds_esc());

    // the tab row hands the keys to the PR rows, not to a filter line; enter opens the older PR, it has the keys
    tab.focus_list();
    tab.key(KeyEvent::from(KeyCode::Down));
    tab.key(KeyEvent::from(KeyCode::Enter));
    let rows = draw(&mut tab, 160);

    assert!(rows.iter().any(|row| row.contains("change 1")), "{rows:#?}");
    assert_eq!(tab.list.opened, Some(PrRef::new("me/app", 1)));
    assert!(tab.holds_esc());
    assert!(rows[0].starts_with(" pull requests · 2 "), "{:?}", rows[0]);

    // esc: the PR stays, the list has the keys again
    assert_eq!(tab.key(KeyEvent::from(KeyCode::Esc)), Out::None);
    assert!(tab.is_detail());
    assert!(!tab.holds_esc());
    assert!(tab.hints().starts_with("←→: filter"));
}

#[test]
fn a_click_in_the_sidebar_opens_the_next_pr() {
    let mut tab = listed();
    let rows = draw(&mut tab, 160);
    let older = row_of(&rows, "change 1");

    // 1 click on a PR of the sidebar: open, the keys in the PR
    click(&mut tab, 10, older);
    draw(&mut tab, 160);

    assert_eq!(tab.list.opened, Some(PrRef::new("me/app", 1)));
    assert!(tab.holds_esc());

    // a click on the other PR: that one opens, 0 esc between
    click(&mut tab, 10, row_of(&rows, "change 2") + 1);
    draw(&mut tab, 160);

    assert_eq!(tab.list.opened, Some(PrRef::new("me/app", 2)));

    // a click on a filter: the list has the keys, the PR stays
    click(&mut tab, 14, 2);

    assert!(tab.is_detail());
    assert!(!tab.holds_esc());

    // a click on the PR: the keys go back to it
    click(&mut tab, 100, 10);

    assert!(tab.holds_esc());
}

#[test]
fn a_narrow_screen_shows_the_list_or_the_pr() {
    let mut tab = listed();
    let rows = draw(&mut tab, 100);

    // the list takes the tab: 1 row per PR, the 1st click picks, the 2nd opens
    let latest = row_of(&rows, "change 2");

    assert!(rows[0].starts_with(" pull requests · 2 "), "{:?}", rows[0]);
    assert!(rows[usize::from(latest)].contains("app  #2"), "{rows:#?}");

    click(&mut tab, 10, latest + 1);

    assert!(!tab.is_detail());

    click(&mut tab, 10, latest + 1);
    let rows = draw(&mut tab, 100);

    assert!(tab.is_detail());
    assert!(!rows[0].contains("pull requests ·"), "{:?}", rows[0]);

    // esc: back to the list
    assert_eq!(tab.key(KeyEvent::from(KeyCode::Esc)), Out::Back);
    assert!(!tab.is_detail());
}

#[test]
fn the_date_picker_of_the_list_keeps_esc_and_the_letters() {
    let mut tab = listed();

    draw(&mut tab, 100);

    assert!(!tab.holds_esc());

    // ↑ on the 1st PR: the line `updated`; enter: the picker
    tab.key(KeyEvent::from(KeyCode::Up));
    tab.key(KeyEvent::from(KeyCode::Enter));

    assert!(tab.holds_esc() && tab.typing() && !tab.list_at_top());
    assert!(tab.hints().contains("enter: pick"), "{}", tab.hints());
    assert!(
        draw(&mut tab, 100)
            .iter()
            .any(|row| row.contains("Mo Tu We Th Fr Sa Su"))
    );

    assert_eq!(tab.key(KeyEvent::from(KeyCode::Esc)), Out::None);
    assert!(!tab.holds_esc() && !tab.typing());
}

/// The prompt under the PR: a title row on a solid box, 0 border; it ends where the 2 panes end.
#[test]
fn the_prompt_is_a_solid_box_as_wide_as_the_2_panes() {
    let mut tab = listed();
    let mut term = ratatui::Terminal::new(ratatui::backend::TestBackend::new(300, 30)).unwrap();

    term.draw(|frame| tab.draw(frame, frame.area(), true)).unwrap();
    let buf = term.backend().buffer().clone();
    let row = |y: u16| (0..300).map(|x| buf[(x, y)].symbol().to_string()).collect::<String>();
    let title = (0..30)
        .find(|y| row(*y).contains(" prompt · tab"))
        .expect("the prompt's title");

    // the sidebar, its gap, 1 column, then 2 panes of 84 columns with 2 between them
    let (left, right) = (62, 62 + 170);

    assert!((0..30).all(|y| !row(y).contains('┌') && !row(y).contains('│')));
    assert_ne!(buf[(left, title + 1)].bg, ratatui::style::Color::Reset);
    assert_ne!(buf[(right - 1, title + 1)].bg, ratatui::style::Color::Reset);
    assert_eq!(buf[(right, title + 1)].bg, ratatui::style::Color::Reset);
}

#[test]
fn a_list_under_100_columns_keeps_the_titles_on_2_rows() {
    let mut tab = listed();
    let rows = draw(&mut tab, 70);
    let title = row_of(&rows, "change 2");

    assert!(rows[usize::from(title) + 1].contains("app #2 · me"), "{rows:#?}");
}

#[test]
fn the_brackets_step_over_a_row_the_view_cannot_show() {
    let mut gitlab = entry(2);

    gitlab.item.provider = crate::infra::gh::Provider::GitLab;
    let mut tab = MergeTab {
        list: PrList::with(vec![entry(3), gitlab, entry(1)]),
        ..Default::default()
    };

    draw(&mut tab, 180);
    let first = tab.list.step(0).map(|pr| pr.number);
    let next = tab.list.step(1).map(|pr| pr.number);

    assert_eq!((first, next), (Some(3), Some(1)));
}

#[test]
fn a_typed_comment_is_still_there_after_the_way_back_to_the_list() {
    let mut tab = listed();
    let pr = PrRef::new("me/app", 1);

    tab.show(&pr);
    let input = &mut tab.detail.as_mut().unwrap().tab().unwrap().input;
    let mut textarea = TextArea::new(true, "");

    textarea.insert("half a thought");
    input.edit = Some((super::super::Edit::Comment, textarea));

    // another PR in between: the 1st one's input waits
    tab.show(&PrRef::new("me/app", 2));

    assert!(!tab.detail.as_ref().unwrap().unsaved());

    tab.parked = tab.detail.take();
    tab.show(&pr);

    assert!(tab.detail.as_ref().unwrap().unsaved());
}

#[test]
fn a_save_that_fails_after_esc_still_says_so() {
    let mut tab = listed();

    tab.show(&PrRef::new("me/app", 1));
    tab.detail.as_mut().unwrap().note = Some("gh: offline".into());
    tab.parked = tab.detail.take();

    assert_eq!(tab.take_note().as_deref(), Some("gh: offline"));
}
