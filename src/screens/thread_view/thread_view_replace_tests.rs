use super::super::*;
use super::*;

const MESSAGE: &str = "@bob finish the parser";

fn view(id: &str) -> (View, Receiver<Msg>) {
    let (tx, rx) = crate::infra::bus::channel();
    let mut view = View::new(id, Path::new("/tmp"), "t", tx);

    view.agents.members = vec!["ada".into()];
    (view, rx)
}

fn queue(view: &mut View) {
    view.thread.busy = ["ada".to_string()].into_iter().collect();
    view.prompt.replace = Some(("bob".into(), "ada".into()));
    view.prompt.input.set_text("@bob (replaces @ada) finish the parser");
    view.submit();

    assert_eq!(view.prompt.input.text(), "");
}

#[test]
fn an_interrupt_gives_the_message_of_a_waiting_replace_back() {
    let (mut view, _rx) = view("replacetest-interrupt");

    queue(&mut view);
    view.interrupt();

    assert_eq!(view.prompt.input.text(), "@bob (replaces @ada) finish the parser");
    assert_eq!(view.prompt.replace, Some(("bob".into(), "ada".into())));
    assert!(view.toast.as_ref().unwrap().0.contains("back in the prompt"));
}

#[test]
fn a_waiting_replace_is_in_the_draft_of_the_next_view() {
    let (mut view, _rx) = view("replacetest-leave");

    queue(&mut view);
    view.save_prompt();

    let (again, _rx) = self::view("replacetest-leave");

    assert_eq!(again.prompt.input.text(), MESSAGE);
}

#[test]
fn a_second_replace_gives_the_message_of_the_first_back() {
    let (mut view, _rx) = view("replacetest-second");

    queue(&mut view);
    view.replace_or_queue("cy".into(), "ada".into(), "@cy".into());

    assert_eq!(view.prompt.input.text(), "@bob (replaces @ada) finish the parser");

    // a replace from the menu has 0 message to give back
    view.prompt.input.set_text("");
    view.interrupt();

    assert_eq!(view.prompt.input.text(), "");
}

#[test]
fn a_replace_that_fails_gives_its_message_back() {
    let (mut view, _rx) = view("replacetest-failed");

    view.prompt.pending.push(Pending {
        replace: Some(("bob".into(), "ada".into())),
        ..Pending::new(MESSAGE)
    });
    view.send_failed(true, "disk full");

    assert_eq!(view.prompt.input.text(), "@bob (replaces @ada) finish the parser");
    assert_eq!(view.prompt.pending.len(), 0);
}

#[test]
fn the_handoff_is_in_the_threads_own_dir_or_in_the_message_of_a_remote_thread() {
    let (view, _rx) = view("replacetest-handoff");
    let mut replacement = Replacement {
        new: "bob".into(),
        old: "ada".into(),
        convo: "the talk".into(),
        task: "the task".into(),
        message: takeover(MESSAGE, "bob", "ada"),
        remote: false,
        id: view.id.clone(),
        tx: view.tx.clone(),
        cwd: "/tmp".into(),
    };
    let document = replacement.document();
    let local = replacement.prompt(&document).unwrap();
    let dir = store::thread_dir(&view.id);

    assert!(local.contains(&format!("Read {}/handoff-", dir.display())), "{local}");
    assert!(!local.contains("the talk"));

    replacement.remote = true;
    let remote = replacement.prompt(&document).unwrap();

    assert!(remote.contains("the talk") && !remote.contains(" Read "), "{remote}");

    let sent = Pending {
        replace: Some(("bob".into(), "ada".into())),
        ..Pending::new(MESSAGE)
    };

    assert!(sent.is_logged_as(&local) && sent.is_logged_as(&remote));
}
