//! activity rows

pub(crate) mod subthreads;

pub(crate) mod subagents;

pub(crate) mod monitors;

mod monitor_output;

pub(crate) mod ship;

mod popup;

/// The time since START (unix ms): `42s`, `3m07s`.
fn took(start: u64) -> String {
    let secs = crate::engine::now_ms().saturating_sub(start) / 1000;

    if secs >= 60 {
        format!("{}m{:02}s", secs / 60, secs % 60)
    } else {
        format!("{secs}s")
    }
}
