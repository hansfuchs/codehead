use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde_json::Value;

use super::{Protocol, Tail, read, watch_setup};
use crate::engine::harness::Out;

/// A protocol that sets up on `{"setup": true}`, refuses `{"bad": true}`, records the rest.
#[derive(Default)]
struct Fake {
    set_up: bool,
    dead: bool,
    queue: std::collections::VecDeque<String>,
    ended: Option<String>,
    seen: Vec<Value>,
}

impl Protocol for Fake {
    const NAME: &'static str = "fake";
    const SETUP: &'static str = "session";

    fn incoming(&mut self, value: &Value) -> Result<(), String> {
        if value["bad"] == true {
            return Err("bad line".into());
        }

        self.set_up |= value["setup"] == true;
        self.seen.push(value.clone());
        Ok(())
    }

    fn set_up(&self) -> bool {
        self.set_up
    }

    fn ended(&self) -> bool {
        self.ended.is_some()
    }

    fn dead(&mut self) -> &mut bool {
        &mut self.dead
    }

    fn pid(&self) -> u32 {
        0
    }

    fn queue(&mut self) -> &mut std::collections::VecDeque<String> {
        &mut self.queue
    }

    fn pump(&mut self) -> Result<(), String> {
        Ok(())
    }

    fn exit(&mut self, _: &Mutex<Vec<String>>, why: &str) {
        self.ended.get_or_insert_with(|| why.to_string());
    }

    fn out(&self, output: Out) {
        let _ = output;
    }
}

fn run(lines: &str) -> Arc<Mutex<Fake>> {
    let state = Arc::new(Mutex::new(Fake::default()));
    let mut child = Command::new("printf")
        .arg(lines)
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let tail: Tail = Arc::default();

    read(&state, child.stdout.take().unwrap(), tail);
    child.wait().unwrap();

    let started = Instant::now();

    while state.lock().unwrap().ended.is_none() && started.elapsed() < Duration::from_secs(5) {
        std::thread::sleep(Duration::from_millis(10));
    }

    state
}

/// The lines reach the protocol; a broken line before the setup ends the session with why;
/// stdout's end ends it.
#[test]
fn lines_reach_the_protocol_a_broken_setup_ends_it() {
    let good = run("{\"setup\": true}\n{\"n\": 1}\n");
    let broken = run("{\"bad\": true}\n{\"n\": 2}\n");

    let good = good.lock().unwrap();
    let broken = broken.lock().unwrap();

    assert_eq!(good.seen.len(), 2);
    assert_eq!(good.ended.as_deref(), Some(""), "stdout closed");
    assert_eq!(broken.ended.as_deref(), Some("fake: bad line"));
    assert!(broken.seen.is_empty(), "0 line read after a broken setup");
}

/// 0 session in time: the watchdog ends it with why.
#[test]
fn the_watchdog_ends_a_session_that_never_sets_up() {
    let state = Arc::new(Mutex::new(Fake::default()));

    watch_setup(&state, Arc::default(), Duration::from_millis(300));
    std::thread::sleep(Duration::from_millis(800));

    assert_eq!(state.lock().unwrap().ended.as_deref(), Some("fake: 0 session after 0s"));
}
