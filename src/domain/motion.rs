//! Motion on or off (setting `motion`): off, the waves, spinners and avatars hold 1 frame, new
//! data shows at once.

use std::sync::atomic::{AtomicBool, Ordering};

static ON: AtomicBool = AtomicBool::new(true);

pub(crate) fn on() -> bool {
    ON.load(Ordering::Relaxed)
}

pub(crate) fn set(on: bool) {
    ON.store(on, Ordering::Relaxed);
}

/// The frame of an animation that ran for MS, 1 frame per EVERY ms. Motion off: the 1st one.
pub(crate) fn frame(ms: u128, every: u128) -> usize {
    frame_if(on(), ms, every)
}

fn frame_if(on: bool, ms: u128, every: u128) -> usize {
    if on { (ms / every) as usize } else { 0 }
}

#[cfg(test)]
#[path = "motion_tests.rs"]
mod tests;
