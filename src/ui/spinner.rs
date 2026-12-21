//! The spinner of a read on its way, from the clock (0 state); the view that draws it asks for the redraws.

const FRAME_MS: u128 = 150;

const FRAMES: [&str; 4] = ["◐", "◓", "◑", "◒"];

/// The spinner's frame now.
pub(crate) fn spin() -> &'static str {
    FRAMES[crate::domain::motion::frame(crate::engine::now_ms().into(), FRAME_MS) % FRAMES.len()]
}
