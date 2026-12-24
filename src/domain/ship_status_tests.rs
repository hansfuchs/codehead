use super::*;

/// A ship runs through its steps; its end stays, the summary names it.
#[test]
fn a_ship_keeps_its_end_until_a_clear() {
    let thread = "shipstatus-0001";

    begin(thread, "`just check`");
    output(thread, "Compiling codehead");

    assert!(running(thread));
    assert!(get(thread).unwrap().summary().starts_with("commit: `just check` runs"));

    step(thread, Step::Draft);
    end(thread, End::Broke("commit: off".into()));
    let status = get(thread).unwrap();

    assert!(!running(thread));
    assert_eq!(status.summary(), "commit: message draft failed: commit: off");
    assert_eq!(status.output, vec!["Compiling codehead".to_string()]);
}

/// A running ship never clears; an ended one does.
#[test]
fn only_an_ended_ship_clears() {
    let thread = "shipstatus-0002";

    begin(thread, "0 check");
    clear(thread);

    assert!(running(thread));

    end(thread, End::CheckFailed("error: x".into()));

    assert_eq!(take_failures(thread).as_deref(), Some("error: x"));
    assert_eq!(take_failures(thread), None, "once");

    clear(thread);

    assert!(get(thread).is_none());
}

/// The drafted message goes to the commit box once.
#[test]
fn the_drafted_message_is_taken_once() {
    let thread = "shipstatus-0003";

    begin(thread, "0 check");
    end(thread, End::Drafted("feat: x".into()));

    assert_eq!(take_message(thread).as_deref(), Some("feat: x"));
    assert_eq!(take_message(thread), None);
    assert!(get(thread).unwrap().summary().starts_with("commit: ready to commit"));
}
