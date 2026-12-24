use super::*;
use crate::engine::store::Event;

const LIMIT: &str = "You've hit your 5-hour limit · resets 2:30pm";
const HOUR: u64 = 3_600_000;

fn event(ts: u64, kind: Kind) -> Event {
    Event {
        ts,
        agent: Some("DNA".into()),
        kind,
    }
}

fn end(error: Option<&str>) -> Kind {
    Kind::TurnEnd {
        cost: 0.0,
        input: 0,
        output: 0,
        cache_read: 0,
        cache_write: 0,
        ctx: 0,
        window: 0,
        ms: 0,
        error: error.map(String::from),
    }
}

fn resume(at: u64, state: &str, sub: &str) -> Kind {
    Kind::Resume {
        at,
        state: state.into(),
        sub: sub.into(),
    }
}

fn says(text: &str) -> Kind {
    Kind::Text { text: text.into() }
}

pub(crate) fn thread_of(events: &[Event]) -> Thread {
    let mut thread = Thread::default();

    for event in events {
        thread.push(event);
    }

    thread
}

/// DNA hits its limit, with the limit as its own last message too.
fn stopped(at: u64) -> Vec<Event> {
    vec![
        event(1, Kind::TurnStart),
        event(2, says(LIMIT)),
        event(3, end(Some(LIMIT))),
        event(4, resume(at, "", "")),
    ]
}

fn notes(thread: &Thread) -> Vec<(Level, String)> {
    thread
        .items
        .iter()
        .filter_map(|item| match item {
            Item::Note(note) if note.level != Level::Gone => {
                Some((note.level, format!("{} {}", note.agent, note.head)))
            }
            _ => None,
        })
        .collect()
}

#[test]
fn a_limit_is_told_once_and_the_line_changes_in_place() {
    let mut events = stopped(HOUR);
    let waiting = thread_of(&events);

    assert_eq!(
        waiting.items.len(),
        1,
        "the limit is no message too: {:?}",
        waiting.items
    );
    assert!(waiting.waits_for_limit("DNA"));
    assert_eq!(
        notes(&waiting),
        [(Level::Line, format!("DNA waits for its limit, back at {}", clock(HOUR)))]
    );

    events.extend([event(HOUR, Kind::TurnStart), event(HOUR + 60_000, says("I go on"))]);
    let back = thread_of(&events);

    assert!(!back.waits_for_limit("DNA"));
    assert_eq!(
        notes(&back),
        [(
            Level::Line,
            format!("DNA waited 1h 00m for its limit, back since {}", clock(HOUR + 60_000))
        )]
    );
}

#[test]
fn a_retry_that_hits_the_limit_again_keeps_the_one_waiting_line() {
    let mut events = stopped(HOUR);

    events.extend(stopped(2 * HOUR).into_iter().map(|again| Event {
        ts: again.ts + HOUR,
        ..again
    }));
    let thread = thread_of(&events);

    assert!(thread.waits_for_limit("DNA"));
    assert_eq!(
        notes(&thread),
        [(
            Level::Line,
            format!("DNA waits for its limit, back at {}", clock(2 * HOUR))
        )]
    );
    assert_eq!(thread.items.len(), 1, "{:?}", thread.items);
}

#[test]
fn a_message_that_only_quotes_the_limit_stays() {
    let quote = format!("The log says: {LIMIT}");
    let thread = thread_of(&[
        event(1, Kind::TurnStart),
        event(2, says(&quote)),
        event(3, end(Some(LIMIT))),
    ]);

    assert!(
        matches!(&thread.items[0], Item::Text { text, .. } if *text == quote),
        "{:?}",
        thread.items
    );
}

#[test]
fn a_limit_of_another_day_names_the_day() {
    let at = 1_766_246_400_000;
    let mut events = stopped(0);

    events.truncate(2);
    events.extend([
        event(at - 48 * HOUR, end(Some(LIMIT))),
        event(at - 48 * HOUR, resume(at, "", "")),
    ]);
    let thread = thread_of(&events);
    let (_, head) = notes(&thread).remove(0);

    assert!(
        head.ends_with(&format!("on {} at {}", crate::domain::chat::weekday(at), clock(at))),
        "{head}"
    );
}

#[test]
fn a_resume_that_failed_three_times_asks_the_owner() {
    let mut events = stopped(HOUR);

    events.push(event(HOUR + 1, resume(0, "failed", "")));
    let thread = thread_of(&events);

    assert_eq!(notes(&thread).len(), 1);
    assert_eq!(notes(&thread)[0].0, Level::Turn);
    assert_eq!(thread.retry_agent(), Some("DNA"));
}

#[test]
fn a_resume_the_owner_turned_off_says_so() {
    let mut events = stopped(HOUR);

    events.push(event(10, resume(0, "off", "")));

    assert_eq!(
        notes(&thread_of(&events)),
        [(Level::Line, "DNA stays stopped at its limit".into())]
    );
}

#[test]
fn a_limit_in_a_sub_thread_names_it() {
    let thread = thread_of(&[event(1, resume(HOUR, "", "fix the login"))]);

    assert_eq!(
        notes(&thread)[0].1,
        format!("DNA in “fix the login” waits for its limit, back at {}", clock(HOUR))
    );
    assert!(!thread.waits_for_limit("DNA"), "DNA itself works");
}
