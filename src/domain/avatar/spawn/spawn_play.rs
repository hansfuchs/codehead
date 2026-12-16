//! A spawn of 1 avatar: which animation, since when, the canvas rows of each frame.

use std::ops::ControlFlow;

use crate::domain::avatar::{Avatar, Status, glyph, now};

/// A spawn under way: animation ANIM of avatar A, started at START (`now()`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Spawn {
    pub anim: usize,
    pub start: f32,
}

/// Seconds of the text decode after a spawn.
const REVEAL: f32 = 0.35;

pub(crate) const SPAWN_W: usize = super::CW;
pub(crate) const SPAWN_H: usize = super::CH;
/// Cell of the 7x4 sprite in the spawn canvas.
pub(crate) const SPAWN_AT: (usize, usize) = (3, 1);

impl Spawn {
    /// A random animation none of TAKEN (the ones playing), starting now.
    pub(crate) fn random_except(taken: &[usize]) -> Spawn {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |elapsed| u64::from(elapsed.subsec_nanos()));
        let count = super::count();
        let mut anim = (crate::domain::avatar::regi::hash(nanos) * count as f32) as usize % count;

        // the next free one (all taken: any)
        find_unused_animation(taken, count, &mut anim);

        // tests read the screens: a spawn over them would hide the cards. Motion off: over too
        let start = if cfg!(test) || !crate::domain::motion::on() {
            now() - 1000.0
        } else {
            now()
        };

        Spawn { anim, start }
    }

    /// The flash after the snap included.
    pub(crate) fn done(&self) -> bool {
        now() - self.start > self.end()
    }

    /// Seconds from START to the end of the flash.
    fn end(&self) -> f32 {
        super::timing(self.anim).2 + 0.15
    }

    /// Progress 0..1 of the text decode after the spawn (0: spawn under way, 1: text shown).
    pub(crate) fn reveal(&self) -> f32 {
        ((now() - self.start - self.end()) / REVEAL).clamp(0.0, 1.0)
    }

    /// Spawn and text decode over.
    pub(crate) fn over(&self) -> bool {
        self.reveal() >= 1.0
    }

    /// The shape the goo forms: the frame of status S at the snap (the 1st frame the status
    /// animation shows after the spawn: 0 jump at the snap).
    pub(crate) fn target(&self, avatar: &Avatar, status: Status) -> Vec<glyph::Cell> {
        avatar.cells(status, self.start + super::timing(self.anim).2)
    }

    /// The 13x6 canvas rows of A (the sprite at `SPAWN_AT`), status S after the snap. None: over.
    pub(crate) fn rows(&self, avatar: &Avatar, status: Status) -> Option<[String; SPAWN_H]> {
        if self.done() {
            return None;
        }

        let live = |_: f32| avatar.cells(status, now());
        let cells = super::render(self.anim, &self.target(avatar, status), &live, now() - self.start);

        Some(std::array::from_fn(|row| {
            cells[row * SPAWN_W..(row + 1) * SPAWN_W]
                .iter()
                .map(|cell| cell.ch)
                .collect()
        }))
    }
}

fn find_unused_animation(taken: &[usize], count: usize, anim: &mut usize) {
    for _ in 0..count {
        if let ControlFlow::Break(()) = stop_at_free_animation(taken, *anim) {
            break;
        }

        *anim = (*anim + 1) % count;
    }
}

fn stop_at_free_animation(taken: &[usize], anim: usize) -> ControlFlow<()> {
    if !taken.contains(&anim) {
        return ControlFlow::Break(());
    }

    ControlFlow::Continue(())
}
