//! The spinner of a read on its way: 1 frame per `FRAME_MS`, from the clock (0 state to keep).
//! The view that draws it asks for a redraw while the read runs.

const FRAME_MS: u128 = 150;

const FRAMES: [&str; 4] = ["◐", "◓", "◑", "◒"];

/// The spinner's frame now.
pub(crate) fn spin() -> &'static str {
    FRAMES[crate::domain::motion::frame(crate::engine::now_ms().into(), FRAME_MS) % FRAMES.len()]
}
