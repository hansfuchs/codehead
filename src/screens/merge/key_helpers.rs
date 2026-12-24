use super::{Act, Edit, KeyCode, KeyEvent, KeyModifiers, Kind, Menu, Merge, Op, Outcome, Stop, TextArea, twice};
use super::{EditState, PendingAct, Pr, resolve_pending};

impl Merge {
    /// The changes view: a key on the views row. ←→: view; ↓, enter: into the diff.
    pub(super) fn bar_key(&mut self, stop: Stop, key: KeyEvent) -> Act {
        dispatch_bar_key(self, stop, key)
    }

    pub(super) fn edit_key(&mut self, key: KeyEvent) -> Act {
        dispatch_edit_key(self, key)
    }

    pub(super) fn menu_key(&mut self, key: KeyEvent) -> Act {
        dispatch_menu_key(self, key)
    }
}

fn dispatch_bar_key(merge: &mut Merge, stop: Stop, key: KeyEvent) -> Act {
    let to = |merge: &mut Merge, focus: Option<Stop>| {
        if let Some(tab) = merge.tab() {
            tab.focus = focus;
        }
    };

    match (stop, key.code) {
        (Stop::Subs, KeyCode::Left | KeyCode::Right) => {
            let act = merge.step_sub(if key.code == KeyCode::Right { 1 } else { -1 });

            to(merge, Some(Stop::Subs));
            return act;
        }
        (Stop::Subs, KeyCode::Down | KeyCode::Char('j')) | (_, KeyCode::Enter) => to(merge, None),
        _ => {}
    }

    Act::None
}

fn dispatch_edit_key(merge: &mut Merge, key: KeyEvent) -> Act {
    let save = key.code == KeyCode::Enter
        && (key
            .modifiers
            .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT | KeyModifiers::SUPER));

    let Some(tab) = merge.tab() else {
        return Act::None;
    };
    let Some((edit, textarea)) = tab.input.edit.as_mut() else {
        return Act::None;
    };

    let single = matches!(edit, Edit::Title);

    // esc: closes; edited text only on a 2nd esc (esc never drops edits unasked)
    if key.code == KeyCode::Esc {
        let dirty = textarea.edited();
        if !crate::ui::textarea::esc_drops(&mut tab.input.esc_at, dirty) {
            return Act::Toast("esc again: drop the edit · ctrl+enter: save".into());
        }

        tab.input.edit = None;
        return if dirty {
            Act::Toast("edit dropped".into())
        } else {
            Act::None
        };
    }

    if save || (single && key.code == KeyCode::Enter) {
        let op = match edit_op(edit, textarea.text()) {
            Ok(op) => op,
            Err(why) => return Act::Toast(why.into()),
        };

        if tab.input.busy.is_some() {
            return Act::Toast("gh: 1 edit at a time".into());
        }

        tab.input.edit = None;
        show_edit(tab, &op);

        return merge.run(&op);
    }

    if let Outcome::Ignored = textarea.key(key)
        && key.code == KeyCode::Enter
        && !single
    {
        textarea.newline();
    }

    Act::None
}

/// What saves TEXT of EDIT. Err: why it cannot (the input stays).
fn edit_op(edit: &Edit, text: String) -> Result<Op, &'static str> {
    Ok(match *edit {
        Edit::Title if text.trim().is_empty() => return Err("a title needs text"),
        Edit::Title => Op::Title(text.trim().to_string()),
        Edit::Body => Op::Body(text),
        _ if text.trim().is_empty() => return Err("0 text: 0 comment · esc: close"),
        Edit::Comment => Op::Comment(text),
        Edit::RequestChanges => Op::RequestChanges(text),
        Edit::Reply(id) => Op::Reply(id, text),
        Edit::Change(kind, id) => Op::Edit(kind, id, text),
    })
}

/// A new title or description at once on screen (the read confirms).
fn show_edit(tab: &mut super::Tab, op: &Op) {
    let Some(pr) = &mut tab.pr else { return };

    tab.input.before = Some((pr.title.clone(), pr.body.clone()));

    match op {
        Op::Title(title) => pr.title.clone_from(title),
        Op::Body(body) => pr.body.clone_from(body),
        _ => {}
    }
}

/// gh refused OP: the PR shows what it was, OP's text waits for its input.
pub(super) fn take_back(tab: &mut super::Tab, op: Op) {
    if let (Some(pr), Some((title, body))) = (&mut tab.pr, tab.input.before.take()) {
        match &op {
            Op::Title(_) => pr.title = title,
            Op::Body(_) => pr.body = body,
            _ => {}
        }
    }

    tab.input.failed = Some(op);
}

/// The text gh refused, in its input again (another open input first). True: a redraw is due.
pub(super) fn reopen(tab: &mut super::Tab) -> bool {
    if tab.input.edit.is_some() || tab.input.menu.is_some() || tab.sub == super::Sub::Changes {
        return false;
    }

    let (edit, text) = match tab.input.failed.take() {
        Some(Op::Title(text)) => (Edit::Title, text),
        Some(Op::Body(text)) => (Edit::Body, text),
        Some(Op::Comment(text)) => (Edit::Comment, text),
        Some(Op::RequestChanges(text)) => (Edit::RequestChanges, text),
        Some(Op::Reply(id, text)) => (Edit::Reply(id), text),
        Some(Op::Edit(kind, id, text)) => (Edit::Change(kind, id), text),
        _ => return false,
    };

    let mut textarea = TextArea::new(matches!(edit, Edit::Title), "");

    // typed, not set: esc asks before it drops the text
    textarea.insert(&text);
    tab.input.edit = Some((edit, textarea));

    true
}

fn dispatch_menu_key(merge: &mut Merge, key: KeyEvent) -> Act {
    let filter_text = match merge.tab_ref().and_then(|tab| tab.input.menu.as_ref()) {
        Some(Menu::Labels { filter, .. }) => filter.text(),
        _ => String::new(),
    };

    let label_opts = merge.label_opts(&filter_text);
    let pr = merge.tab_ref().and_then(|tab| tab.pr.clone());

    let Some(tab) = merge.tab() else {
        return Act::None;
    };

    let pending = update_menu(tab, key, &label_opts, pr.as_ref());

    resolve_pending(merge, pending)
}

fn update_menu(
    tab: &mut super::Tab,
    key: KeyEvent,
    label_opts: &[crate::infra::gh::Label],
    pr: Option<&Pr>,
) -> PendingAct {
    let Some(menu) = tab.input.menu.as_mut() else {
        return PendingAct::Act(Act::None);
    };

    if key.code == KeyCode::Esc {
        tab.input.menu = None;
        return PendingAct::Act(Act::None);
    }

    let count = match menu {
        Menu::Status(_, options) => options.len(),
        Menu::Mine { .. } => 2,
        Menu::Labels { .. } => label_opts.len(),
    };

    let keys = if matches!(menu, Menu::Labels { .. }) {
        crate::ui::list_nav::Keys::UnderInput
    } else {
        crate::ui::list_nav::Keys::All
    };

    let cur = match menu {
        Menu::Status(cur, _) | Menu::Mine { cur, .. } | Menu::Labels { cur, .. } => cur,
    };

    match key.code {
        // the labels' filter: home / end move its cursor
        KeyCode::Up | KeyCode::Down | KeyCode::PageUp | KeyCode::PageDown | KeyCode::Home | KeyCode::End
            if let Some(next) = crate::ui::list_nav::key(&key, *cur, count, crate::ui::dropdown::MAX_ROWS, keys) =>
        {
            *cur = next;
        }
        KeyCode::Enter => {
            let selection = *cur;

            return select_menu(tab, label_opts, pr, selection);
        }

        _ => {
            if let Menu::Labels { filter, cur } = menu {
                filter.key(key);
                *cur = 0;
            }
        }
    }

    PendingAct::Act(Act::None)
}

fn select_menu(
    tab: &mut super::Tab,
    label_opts: &[crate::infra::gh::Label],
    pr: Option<&Pr>,
    selection: usize,
) -> PendingAct {
    let Some(menu) = tab.input.menu.as_mut() else {
        return PendingAct::Act(Act::None);
    };

    match menu {
        Menu::Status(_, options) => {
            let op = options.get(selection).map(|x| x.1.clone());

            // close: a 2nd enter within ARM (the menu stays open for it)
            if matches!(op, Some(Op::Close)) && !twice(tab, Stop::Status, "close") {
                return PendingAct::Act(Act::Toast("enter again: close the pull request".into()));
            }

            tab.input.menu = None;

            // changes requested: GitHub wants the reason, the input opens for it
            if matches!(op, Some(Op::RequestChanges(_))) {
                super::navigation::edit_review(tab);
                return PendingAct::Act(Act::None);
            }

            if let Some(op) = op {
                return PendingAct::Operation(op);
            }
        }
        Menu::Mine { kind, id, armed, .. } => {
            let choice = CommentChoice {
                selection,
                kind: *kind,
                id: *id,
                armed: armed.is_some_and(|at| at.elapsed() < super::ARM),
            };
            if let Some(pending) = select_comment_action(&mut tab.input, pr, choice) {
                return pending;
            }
        }
        Menu::Labels { .. } => {
            tab.input.menu = None;

            if let Some(label) = label_opts.get(selection) {
                return PendingAct::Operation(Op::AddLabel(label.name.clone()));
            }
        }
    }

    PendingAct::Act(Act::None)
}

fn select_comment_action(input: &mut EditState, pr: Option<&Pr>, choice: CommentChoice) -> Option<PendingAct> {
    let CommentChoice {
        selection,
        kind,
        id,
        armed,
    } = choice;

    let mut comments = pr
        .into_iter()
        .flat_map(|pr| &pr.threads)
        .flat_map(|thread| std::iter::once(&thread.root).chain(&thread.replies));

    let Some(chosen) = comments.find(|comment| comment.kind == kind && comment.id == id) else {
        input.menu = None;
        return Some(PendingAct::Act(Act::None));
    };

    if selection == 0 {
        input.menu = None;
        let mut textarea = TextArea::new(false, "");

        textarea.set_text(&chosen.body);
        textarea.move_end();
        input.edit = Some((Edit::Change(kind, id), textarea));
    } else if chosen.kind == Kind::Review {
        input.menu = None;
        return Some(PendingAct::Act(Act::Toast(
            "a review's text cannot be deleted: edit it".into(),
        )));
    } else if !armed {
        if let Some(Menu::Mine { armed, .. }) = input.menu.as_mut() {
            *armed = Some(super::Instant::now());
        }

        return Some(PendingAct::Act(Act::Toast("enter again: delete the comment".into())));
    } else {
        input.menu = None;
        return Some(PendingAct::Operation(Op::Delete(kind, id)));
    }

    None
}

#[derive(Clone, Copy)]
struct CommentChoice {
    selection: usize,
    kind: Kind,
    id: u64,
    armed: bool,
}
