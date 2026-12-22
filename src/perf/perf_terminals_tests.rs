use std::time::{Duration, Instant};

use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::layout::Rect;

use super::bench;
use crate::domain::terminals;
use crate::features::terminals::{Pane, Place, Wants, layout};
use crate::infra::fixture::temp_dir;

fn full(dir: &std::path::Path) -> bool {
    terminals::with(dir, |all| {
        all.all
            .iter()
            .all(|terminal| terminal.visible().matches("perf").count() > 40)
    })
}

/// 3 tiles full of colored text: what a frame costs while programs write.
#[test]
#[ignore = "perf: just perf"]
fn terminals_draw_3_tiles_200x60() {
    let dir = temp_dir("perf-terminals");
    let place = Place {
        dir: &dir,
        pending: false,
        chat: "chat",
    };
    let body = Rect::new(0, 0, 200, 60);
    let mut pane = Pane::default();
    let mut screen = Terminal::new(TestBackend::new(200, 60)).unwrap();

    terminals::with(&dir, |all| {
        all.open = true;
        (0..3).for_each(|_| all.add(true, (80, 18)).expect("a terminal"));

        for pty in all.all.iter().filter_map(|terminal| terminal.pty.as_ref()) {
            pty.write(b"yes \"$(printf '\\033[31mperf \\033[42mperf \\033[0mperf perf')\" | head -400\n".to_vec());
        }
    });

    let started = Instant::now();

    while !full(&dir) {
        assert!(started.elapsed() < Duration::from_secs(10), "the text never came");

        std::thread::sleep(Duration::from_millis(20));
    }

    bench("terminals draw 3 tiles 200x60", || {
        let wants = Wants {
            chat: None,
            chat_keys: false,
            terminals: true,
            terminal_keys: false,
            shape: pane.shape(),
        };

        pane.place(layout(body, wants), body, &place);

        screen
            .draw(|frame| {
                pane.draw(frame, &place);
            })
            .unwrap();
    });
}
