use super::test_support::*;
use super::*;

fn typed(merge: &mut Merge, text: &str) {
    for character in text.chars() {
        key(merge, KeyCode::Char(character));
    }
}

fn save(merge: &mut Merge) -> Act {
    merge.key(KeyEvent::new(KeyCode::Enter, KeyModifiers::CONTROL))
}

fn edit_text(merge: &Merge) -> Option<String> {
    merge
        .tab_ref()?
        .input
        .edit
        .as_ref()
        .map(|(_, textarea)| textarea.text())
}

fn open(merge: &mut Merge, stop: Stop) {
    merge.tab().unwrap().focus = Some(stop);
    key(merge, KeyCode::Enter);
}

/// A background read of the PR with one more thread at the top.
fn read_with_new_comment(merge: &mut Merge) {
    let mut read = pr();

    read.threads.insert(
        0,
        gh::Thread {
            root: gh::Comment {
                kind: Kind::Issue,
                id: 9,
                author: "me".into(),
                body: "newest".into(),
                mine: true,
                ..Default::default()
            },
            ..Default::default()
        },
    );
    merge.tx.send(Res::Pr(read.pr.clone(), Box::new(Ok(read)))).unwrap();
    merge.poll(false);
}

fn click_at(merge: &mut Merge, column: u16, row: u16) -> Act {
    merge.mouse(MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column,
        row,
        modifiers: KeyModifiers::NONE,
    })
}

#[test]
fn delete_hits_the_comment_its_menu_was_opened_on() {
    let mut merge = with(pr());

    open(&mut merge, Stop::Comment(1, 1));
    key(&mut merge, KeyCode::Down);
    key(&mut merge, KeyCode::Enter);
    read_with_new_comment(&mut merge);
    merge.tab().unwrap().input.busy = None;
    key(&mut merge, KeyCode::Enter);

    let busy = merge.tab_ref().unwrap().input.busy.clone();

    assert!(matches!(busy, Some(Op::Delete(Kind::Line, 3))), "{busy:?}");
}

#[test]
fn a_delete_asked_long_ago_asks_again() {
    let mut merge = with(pr());

    open(&mut merge, Stop::Comment(1, 1));
    key(&mut merge, KeyCode::Down);
    key(&mut merge, KeyCode::Enter);

    if let Some(Menu::Mine { armed, .. }) = &mut merge.tab().unwrap().input.menu {
        *armed = Instant::now().checked_sub(ARM);
    }

    assert_eq!(
        key(&mut merge, KeyCode::Enter),
        Act::Toast("enter again: delete the comment".into())
    );
}

#[test]
fn a_changed_merge_button_asks_again() {
    let mut merge = with(Pr {
        auto_merge: Some("SQUASH".into()),
        ..pr()
    });

    merge.tab().unwrap().focus = Some(Stop::Merge);

    assert_eq!(
        key(&mut merge, KeyCode::Enter),
        Act::Toast("enter again: auto-merge off".into())
    );

    merge.tab().unwrap().pr = Some(pr());
    let again = key(&mut merge, KeyCode::Enter);

    assert!(
        matches!(&again, Act::Toast(text) if text.starts_with("enter again: merge")),
        "{again:?}"
    );
}

#[test]
fn a_text_stays_while_another_edit_runs() {
    let mut merge = with(pr());

    open(&mut merge, Stop::NewComment);
    typed(&mut merge, "long text");
    merge.tab().unwrap().input.busy = Some(Op::Approve);

    assert_eq!(save(&mut merge), Act::Toast("gh: 1 edit at a time".into()));
    assert_eq!(edit_text(&merge).as_deref(), Some("long text"));
}

#[test]
fn a_refused_text_is_back_in_its_input() {
    let mut merge = with(pr());

    merge.tab().unwrap().pr.as_mut().unwrap().title = "Mine".into();
    merge.tab().unwrap().input.before = Some(("Add X".into(), "the body".into()));
    merge
        .tx
        .send(Res::Op(pr().pr, Op::Title("Mine".into()), Err("offline".into())))
        .unwrap();
    merge.poll(false);

    assert_eq!(edit_text(&merge).as_deref(), Some("Mine"));
    assert_eq!(merge.tab_ref().unwrap().pr.as_ref().unwrap().title, "Add X");
    assert_eq!(merge.note.as_deref(), Some("gh: offline"));
    assert!(merge.unsaved());
}

#[test]
fn a_refused_text_waits_for_the_open_input() {
    let mut merge = with(pr());

    open(&mut merge, Stop::NewComment);
    typed(&mut merge, "second");
    merge
        .tx
        .send(Res::Op(pr().pr, Op::Comment("first".into()), Err("offline".into())))
        .unwrap();
    merge.poll(false);

    assert_eq!(edit_text(&merge).as_deref(), Some("second"));

    key(&mut merge, KeyCode::Esc);
    key(&mut merge, KeyCode::Esc);
    merge.poll(false);

    assert_eq!(edit_text(&merge).as_deref(), Some("first"));
}

#[test]
fn a_click_elsewhere_keeps_typed_text_and_closes_an_untouched_input() {
    let mut merge = with(pr());

    open(&mut merge, Stop::NewComment);
    draw(&mut merge, 100, 60);
    let (title, _) = *merge.layout.hits.iter().find(|(_, stop)| *stop == Stop::Title).unwrap();

    typed(&mut merge, "keep");
    let act = click_at(&mut merge, title.x, title.y);

    assert!(matches!(act, Act::Toast(_)), "{act:?}");
    assert_eq!(edit_text(&merge).as_deref(), Some("keep"));

    key(&mut merge, KeyCode::Esc);
    key(&mut merge, KeyCode::Esc);
    open(&mut merge, Stop::NewComment);
    click_at(&mut merge, title.x, title.y);

    assert_eq!(edit_text(&merge), None);
}

#[test]
fn an_edit_in_a_resolved_thread_shows_its_input() {
    let mut resolved = pr();

    resolved.threads[1].resolved = true;
    resolved.threads[1].root.mine = true;
    let mut merge = with(resolved);

    open(&mut merge, Stop::Comment(1, 0));
    key(&mut merge, KeyCode::Enter);

    assert!(draw(&mut merge, 100, 60).contains("edit comment · ctrl+enter"));
}

#[test]
fn a_reply_below_many_replies_scrolls_into_view() {
    let mut long = pr();
    let reply = long.threads[1].replies[0].clone();

    long.threads[1].replies = (0..20)
        .map(|i| gh::Comment {
            id: 100 + i,
            ..reply.clone()
        })
        .collect();
    let mut merge = with(long);

    open(&mut merge, Stop::Comment(1, 0));

    assert!(draw(&mut merge, 100, 24).contains("reply · ctrl+enter"));
}

#[test]
fn a_click_into_the_diff_takes_the_keys_from_the_views_row() {
    let mut merge = with(pr());

    draw(&mut merge, 120, 40);
    key(&mut merge, KeyCode::Char('>'));

    while merge.tab_ref().unwrap().sub != Sub::Changes {
        key(&mut merge, KeyCode::Char('>'));
    }

    merge.tab().unwrap().focus = Some(Stop::Subs);
    draw(&mut merge, 120, 40);
    let body = merge.layout.body_area;

    click_at(&mut merge, body.x + 2, body.y + 2);

    assert_eq!(focus(&merge), None);
}

#[test]
fn a_failed_branch_read_keeps_the_known_prs() {
    let mut merge = Merge::new(true, vec![PrRef::new("acme/api", 1), PrRef::new("acme/api", 2)]);

    merge.cur = 1;
    merge
        .tx
        .send(Res::Prs(vec![PrRef::new("acme/web", 3)], Some("offline".into())))
        .unwrap();
    merge.poll(false);

    assert_eq!(merge.prs.iter().map(|pr| pr.number).collect::<Vec<_>>(), [1, 2, 3]);
    assert_eq!(merge.current().unwrap().number, 2);
    assert_eq!(merge.assoc_error.as_deref(), Some("offline"));
}

#[test]
fn an_open_input_has_no_menu_rows() {
    let mut merge = with(pr());

    open(&mut merge, Stop::NewComment);

    assert_eq!(merge.ctx_items().1.len(), 0);
}
