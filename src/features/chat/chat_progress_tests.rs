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
fn the_estimate_is_the_median_of_the_finished_turns_and_grows_with_a_long_turn() {
    let mut thread = Thread::default();

    // 0 finished turn: the 1st estimate (2 min)
    turn(&mut thread, 0, None);

    assert_eq!(thread.progress("ada", 30_000), Some((0.25, 90_000)));

    end(&mut thread, 40_000);
    turn(&mut thread, 100_000, Some(120_000));
    turn(&mut thread, 200_000, Some(260_000));
    turn(&mut thread, 300_000, None);

    // turns of 40 s, 20 s, 60 s: 40 s
    assert_eq!(thread.progress("ada", 310_000), Some((0.25, 30_000)));

    // past the estimate: 90 % done, the rest 1/9 of the time spent
    let (share, left) = thread.progress("ada", 390_000).unwrap();

    assert!((share - 0.9).abs() < 1e-9 && left == 10_000, "{share} {left}");
    assert_eq!(thread.progress("bob", 1), None);
}

#[test]
fn the_bar_is_at_least_the_wave_and_names_the_time_left() {
    let mut thread = Thread::default();

    turn(&mut thread, 0, None);

    let start = text(&bar(&thread, &wave(33), 0, 1_000));
    let half = text(&bar(&thread, &wave(33), 1, 60_000));

    assert_eq!(start, format!("░▒▓{} ~1m 59s", "┄".repeat(21)));
    assert_eq!(half, format!("▒▓▒░▒▓▒░▒▓▒░{} ~1m 00s", "┄".repeat(12)));

    // a thin box: the wave alone
    assert_eq!(text(&bar(&thread, &wave(3), 2, 60_000)), "▓▒░");
}
