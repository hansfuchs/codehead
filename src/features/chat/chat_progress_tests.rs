use super::*;
use crate::engine::store::{Event, Kind};

fn end(thread: &mut Thread, ts: u64) {
    thread.push(&Event {
        ts,
        agent: Some("ada".into()),
        kind: Kind::TurnEnd {
            cost: 0.0,
            input: 0,
            output: 0,
            cache_read: 0,
            cache_write: 0,
            ctx: 0,
            window: 0,
            ms: 0,
            error: None,
        },
    });
}

fn turn(thread: &mut Thread, start: u64, finish: Option<u64>) {
    thread.push(&Event {
        ts: start,
        agent: Some("ada".into()),
        kind: Kind::TurnStart,
    });

    if let Some(ts) = finish {
        end(thread, ts);
    }
}

fn text(line: &Line) -> String {
    line.spans.iter().map(|span| span.content.as_ref()).collect()
}

fn wave(room: u16) -> Wave {
    Wave {
        row: 0,
        col: 0,
        color: Color::Reset,
        agent: "ada".into(),
        room,
    }
}

#[test]
fn the_time_left_is_the_median_rest_of_the_turns_longer_than_the_open_one() {
    let mut thread = Thread::default();

    // 0 finished turn: 0 estimate
    turn(&mut thread, 0, None);

    assert_eq!(thread.time_left("ada", 30_000), None);

    end(&mut thread, 40_000);
    turn(&mut thread, 100_000, Some(120_000));
    turn(&mut thread, 200_000, Some(260_000));
    turn(&mut thread, 300_000, None);

    // turns of 40 s, 20 s, 60 s; 10 s in: 30 s, 10 s, 50 s left of them: 30 s
    assert_eq!(thread.time_left("ada", 310_000), Some(30_000));

    // 30 s in: only the turns of 40 s and 60 s count: 10 s, 30 s left
    assert_eq!(thread.time_left("ada", 330_000), Some(30_000));

    // 50 s in: 1 longer turn is a guess, 0 number
    assert_eq!(thread.time_left("ada", 350_000), None);
    assert_eq!(thread.time_left("bob", 1), None);
}

#[test]
fn the_border_shows_the_wave_and_the_time_left() {
    let mut thread = Thread::default();

    turn(&mut thread, 0, Some(40_000));
    turn(&mut thread, 100_000, Some(160_000));
    turn(&mut thread, 300_000, None);

    assert_eq!(text(&bar(&thread, &wave(12), 0, 310_000)), "░▒▓ ~50s");
    assert_eq!(text(&bar(&thread, &wave(12), 1, 399_000)), "▒▓▒");

    // a thin box: the wave alone
    assert_eq!(text(&bar(&thread, &wave(3), 2, 310_000)), "▓▒░");
}
