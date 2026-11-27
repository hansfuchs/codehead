//! Agent avatars: animated 7x4 braille portraits, 7 categories (made in the lab, lab/):
//! - REGI: the regi successors (regi.rs): a 1-dot braille wireframe rock, eye dots that talk and
//!   blink by status, the rocks float
//! - GEO, BIO, SPACE (families.rs): ray marched shapes (sdf.rs, geo.rs and the bases' files),
//!   each with its own motion; A solid (solid.rs), B outline: only the silhouette and the folds
//!
//! An avatar: a category, an index, an eye pattern (regi; None: its own) and a float speed.
//! Saved as `regi:12`, `regi:12 eyes=3 speed=0.5`, `geo:40 speed=2`, `geob:40`, `bio:3`,
//! `spaceb:12`. Regi ids: catalog indices (2 hidden from the picker); the others: the family's.
//! Spawn: spawn.rs, the agent forming out of braille goo on a 13x6 canvas.

use std::fmt::Write as _;
pub(crate) mod bio;
pub(crate) mod families;
pub(crate) mod gems;
pub(crate) mod geo;
pub(crate) mod glyph;
pub(crate) mod kit;
pub(crate) mod math;
pub(crate) mod regi;
pub(crate) mod sdf;
pub(crate) mod solid;
pub(crate) mod space;
pub(crate) mod spawn;

use std::ops::ControlFlow;
use std::sync::OnceLock;
use std::time::Instant;

pub(crate) const WIDTH: usize = 7;
pub(crate) const HEIGHT: usize = 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Cat {
    Regi,
    Geo,
    GeoB,
    Bio,
    BioB,
    Space,
    SpaceB,
}

pub(crate) const CATS: [Cat; 7] = [
    Cat::Regi,
    Cat::Geo,
    Cat::GeoB,
    Cat::Bio,
    Cat::BioB,
    Cat::Space,
    Cat::SpaceB,
];

/// A family of ray marched shapes: geo, bio, space.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Family {
    Geo,
    Bio,
    Space,
}

/// Regi catalog indices the picker leaves out (screen · bob, screen · float); their ids still load.
const HIDDEN_REGI: [usize; 2] = [10, 11];

impl Cat {
    /// The key in an avatar id.
    pub(crate) fn name(self) -> &'static str {
        match self {
            Cat::Regi => "regi",
            Cat::Geo => "geo",
            Cat::GeoB => "geob",
            Cat::Bio => "bio",
            Cat::BioB => "biob",
            Cat::Space => "space",
            Cat::SpaceB => "spaceb",
        }
    }

    /// The name the picker shows.
    pub(crate) fn label(self) -> &'static str {
        match self {
            Cat::Regi => "REGI",
            Cat::Geo => "GEO A",
            Cat::GeoB => "GEO B",
            Cat::Bio => "BIO A",
            Cat::BioB => "BIO B",
            Cat::Space => "SPACE A",
            Cat::SpaceB => "SPACE B",
        }
    }

    /// The family and the render (true: outline) of a ray marched category.
    fn family(self) -> Option<(Family, bool)> {
        match self {
            Cat::Regi => None,
            Cat::Geo => Some((Family::Geo, false)),
            Cat::GeoB => Some((Family::Geo, true)),
            Cat::Bio => Some((Family::Bio, false)),
            Cat::BioB => Some((Family::Bio, true)),
            Cat::Space => Some((Family::Space, false)),
            Cat::SpaceB => Some((Family::Space, true)),
        }
    }

    /// The avatars the picker shows.
    pub(crate) fn count(self) -> usize {
        self.ids() - if self == Cat::Regi { HIDDEN_REGI.len() } else { 0 }
    }

    /// The ids that load: 0..ids.
    fn ids(self) -> usize {
        match self.family() {
            None => regi::all().len(),
            Some((group, _)) => family(group).len(),
        }
    }

    /// The id of picker slot SLOT (regi: past the hidden ones).
    pub(crate) fn index(self, slot: usize) -> usize {
        if self != Cat::Regi {
            return slot;
        }

        HIDDEN_REGI
            .iter()
            .fold(slot, |index, hidden| if index >= *hidden { index + 1 } else { index })
    }

    /// The picker slot of id INDEX (a hidden regi: the slot after it).
    pub(crate) fn slot(self, index: usize) -> usize {
        if self != Cat::Regi {
            return index;
        }

        index - HIDDEN_REGI.iter().filter(|hidden| **hidden < index).count()
    }

    fn parse(text: &str) -> Option<Cat> {
        CATS.into_iter().find(|cat| cat.name() == text)
    }
}

/// The shapes of FAMILY in picker order: geo starts with 4 of the first solids, then the
/// family's catalog entries (geo.rs: geo, bio, space in a row).
pub(crate) fn family(group: Family) -> &'static [sdf::Shape] {
    static LISTS: OnceLock<[Vec<sdf::Shape>; 3]> = OnceLock::new();

    let lists = LISTS.get_or_init(|| {
        let (geo_count, bio_count) = (families::GEO.len(), families::BIO.len());
        let entries = |range: std::ops::Range<usize>| range.map(|i| sdf::Shape::Geo(i as u16));
        let solids = families::SOLIDS.iter().map(|(shape, _)| *shape);

        [
            solids.chain(entries(0..geo_count)).collect(),
            entries(geo_count..geo_count + bio_count).collect(),
            entries(geo_count + bio_count..geo::all().len()).collect(),
        ]
    });

    &lists[group as usize]
}

/// The name of SHAPE.
fn shape_name(shape: sdf::Shape) -> String {
    match shape {
        sdf::Shape::Geo(i) => geo::all()[usize::from(i)].name.clone(),
        other => other.name().to_string(),
    }
}

/// Status an avatar acts out.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub(crate) enum Status {
    Working,
    Thinking,
    #[default]
    Idle,
    Blocked,
    Done,
}

pub(crate) const STATUSES: [Status; 5] = [
    Status::Working,
    Status::Thinking,
    Status::Idle,
    Status::Blocked,
    Status::Done,
];

impl Status {
    pub(crate) fn name(self) -> &'static str {
        match self {
            Status::Working => "working",
            Status::Thinking => "thinking",
            Status::Idle => "idle",
            Status::Blocked => "blocked",
            Status::Done => "done",
        }
    }

    fn index(self) -> usize {
        STATUSES.iter().position(|status| *status == self).unwrap_or(2)
    }
}

/// Float speeds the picker cycles through.
pub(crate) const SPEEDS: [f32; 5] = [1.0, 0.5, 0.25, 2.0, 3.0];

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Avatar {
    pub cat: Cat,
    pub idx: usize,
    /// Regi: index into `regi::PATTERNS` (None: the avatar's own).
    pub eyes: Option<usize>,
    pub speed: f32,
}

impl Default for Avatar {
    fn default() -> Avatar {
        Avatar {
            cat: Cat::Regi,
            idx: 0,
            eyes: None,
            speed: 1.0,
        }
    }
}

impl Avatar {
    /// `regi:12 eyes=3 speed=0.5`. None: not an avatar id (an old sprite id, `custom`).
    pub(crate) fn parse(id: &str) -> Option<Avatar> {
        let mut words = id.split_whitespace();
        let (cat, idx) = words.next()?.split_once(':')?;
        let cat = Cat::parse(cat)?;
        let idx: usize = idx.parse().ok()?;

        if idx >= cat.ids() {
            return None;
        }

        let mut avatar = Avatar {
            cat,
            idx,
            eyes: None,
            speed: 1.0,
        };

        parse_avatar_options(words, &mut avatar);

        Some(avatar)
    }

    pub(crate) fn id(&self) -> String {
        let mut text = format!("{}:{}", self.cat.name(), self.idx);

        if let Some(pattern) = self.eyes {
            let _ = write!(text, " eyes={pattern}");
        }

        if self.speed.to_bits() != 1.0_f32.to_bits() {
            let _ = write!(text, " speed={}", self.speed);
        }

        text
    }

    /// Name for the picker: the shape, the eyes.
    pub(crate) fn name(&self) -> String {
        match self.cat {
            Cat::Regi => regi::all()[self.idx].name(self.look()),
            _ => self
                .cat
                .family()
                .map_or_else(String::new, |(group, _)| shape_name(family(group)[self.idx])),
        }
    }

    fn look(&self) -> regi::Look {
        regi::Look {
            pattern: self.eyes.map(|index| regi::PATTERNS[index]),
            speed: self.speed,
        }
    }

    /// The 4 rows (7 cells each) at time T (s) for status S.
    pub(crate) fn rows(&self, status: Status, time: f32) -> [String; HEIGHT] {
        rows(&self.cells(status, time))
    }

    /// The 4 rows at time T for status S and the tone of each cell (0..1 of the color, row by row;
    /// regi: by line coverage, see `regi::render_toned`; geo: 1).
    pub(crate) fn toned(&self, status: Status, time: f32) -> ([String; HEIGHT], Vec<f32>) {
        match self.cat {
            Cat::Regi => {
                let (cells, tones) = regi::render_toned(&regi::all()[self.idx], status.index(), time, self.look());

                (rows(&cells), tones)
            }
            _ => (self.rows(status, time), vec![1.0; WIDTH * HEIGHT]),
        }
    }

    pub(crate) fn cells(&self, status: Status, time: f32) -> Vec<glyph::Cell> {
        let Some((group, outline)) = self.cat.family() else {
            return regi::render(&regi::all()[self.idx], status.index(), time, self.look());
        };

        let shape = family(group)[self.idx];

        if !outline {
            return solid::cells(shape, self.idx, status, time * self.speed);
        }

        let (view, opts) = geo_view(shape, status, time * self.speed, self.idx as f32 * 1.7);
        let mut cells = glyph::outline(&view, WIDTH, HEIGHT, opts);

        solid::overlay(&mut cells, &view, opts.tint);

        cells
    }
}

/// The rows of AVATARS at TIME for STATUS, in order: a grid of them (the picker) on all cores,
/// each thread takes the next avatar (a ray marched avatar: 0.1 to 1 ms; 60 in a row miss the
/// frame).
pub(crate) fn rows_of(avatars: &[Avatar], status: Status, time: f32) -> Vec<[String; HEIGHT]> {
    let threads = std::thread::available_parallelism()
        .map_or(4, std::num::NonZero::get)
        .min(avatars.len().max(1));
    let next = std::sync::atomic::AtomicUsize::new(0);

    let mut drawn: Vec<(usize, [String; HEIGHT])> = std::thread::scope(|scope| {
        let handles: Vec<_> = (0..threads)
            .map(|_| scope.spawn(|| take_rows(avatars, &next, status, time)))
            .collect();

        handles
            .into_iter()
            .flat_map(|handle| handle.join().unwrap_or_default())
            .collect()
    });

    drawn.sort_by_key(|(index, _)| *index);
    drawn.into_iter().map(|(_, rows)| rows).collect()
}

/// 1 thread of `rows_of`: the next avatar of AVATARS (by NEXT) until none is left.
fn take_rows(
    avatars: &[Avatar],
    next: &std::sync::atomic::AtomicUsize,
    status: Status,
    time: f32,
) -> Vec<(usize, [String; HEIGHT])> {
    std::iter::from_fn(|| {
        let index = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);

        avatars.get(index).map(|avatar| (index, avatar.rows(status, time)))
    })
    .collect()
}

fn parse_avatar_options(words: std::str::SplitWhitespace<'_>, avatar: &mut Avatar) {
    for word in words {
        match word.split_once('=') {
            Some(("eyes", eyes)) => avatar.eyes = eyes.parse().ok().filter(|&index| index < regi::PATTERNS.len()),
            Some(("speed", speed)) => {
                parse_avatar_speed(avatar, speed);
            }
            _ => {}
        }
    }
}

fn parse_avatar_speed(avatar: &mut Avatar, speed: &str) {
    avatar.speed = speed
        .parse()
        .ok()
        .filter(|parsed: &f32| parsed.is_finite() && *parsed > 0.0)
        .unwrap_or(1.0);
}

fn rows(cells: &[glyph::Cell]) -> [String; HEIGHT] {
    std::array::from_fn(|row| {
        cells[row * WIDTH..(row + 1) * WIDTH]
            .iter()
            .map(|cell| cell.ch)
            .collect()
    })
}

/// Seconds since the first call: the clock of every avatar.
pub(crate) fn now() -> f32 {
    static T0: OnceLock<Instant> = OnceLock::new();

    #[cfg(test)]
    if let Some(frozen) = FROZEN.with(std::cell::Cell::get) {
        return frozen;
    }

    T0.get_or_init(Instant::now).elapsed().as_secs_f32()
}

#[cfg(test)]
thread_local! {
    /// Clock of [`now`] in tests (None: the real clock): a slow CI runner never moves an animation on.
    static FROZEN: std::cell::Cell<Option<f32>> = const { std::cell::Cell::new(None) };
}

/// Freeze [`now`] of this time at T (None: the real clock again).
#[cfg(test)]
pub(crate) fn freeze(time: Option<f32>) {
    FROZEN.with(|clock| clock.set(time));
}

thread_local! {
    /// How busy the avatar in view is (working 1, thinking 0.4, idle 0.15, else 0): shapes whose
    /// motion is inside them (the diatom's boil, the ufo's beam) read it while they render.
    static ACTIVITY: std::cell::Cell<f32> = const { std::cell::Cell::new(1.0) };
}

pub(crate) fn activity() -> f32 {
    ACTIVITY.with(std::cell::Cell::get)
}

/// The zoom share of SHAPE: the one that keeps it inside the box over its whole animation.
fn zoom_share(shape: sdf::Shape) -> f32 {
    match shape {
        sdf::Shape::Geo(i) => geo::all()[usize::from(i)].zoom,
        other => families::SOLIDS
            .iter()
            .find(|(solid, _)| *solid == other)
            .map_or(1.0, |(_, zoom)| *zoom),
    }
}

/// A geo avatar at time T: the view and render options of status S. The first solids turn by
/// status; the catalog's shapes play their own motion, slowed or stopped by status. Blocked: the
/// warn yellow, a shake now and then; done: dim.
fn geo_view(shape: sdf::Shape, status: Status, time: f32, phase: f32) -> (sdf::View, glyph::Opts) {
    let mut view = sdf::View::new(shape);
    let mut opts = glyph::Opts::new();

    ACTIVITY.with(|cell| {
        cell.set(match status {
            Status::Working => 1.0,
            Status::Thinking => 0.4,
            Status::Idle => 0.15,
            Status::Blocked | Status::Done => 0.0,
        });
    });

    opts.floor = 0.3;
    view.zoom = 1.15 * zoom_share(shape);

    let motion_time = match status {
        Status::Working => time,
        Status::Thinking => time * 0.6,
        Status::Idle => time * 0.25,
        Status::Blocked => 1.0 + phase,
        Status::Done => phase,
    };

    view.time = motion_time;

    if let sdf::Shape::Geo(i) = shape {
        (view.yaw, view.pitch, view.roll) = geo::all()[usize::from(i)].pose(motion_time);
    } else {
        view.pitch = if shape == sdf::Shape::Pyramid { 0.15 } else { 0.45 };

        view.yaw = match status {
            Status::Working => time * 1.8 + phase,
            Status::Thinking => 0.5 * (time * 0.7 + phase).sin(),
            Status::Idle => 0.35 * (time * 0.5 + phase).sin(),
            _ => 0.4,
        };
    }

    match status {
        Status::Blocked => {
            opts.tint = Some(glyph::WARN);

            if (time * 0.8 + phase).fract() < 0.25 {
                view.yaw += (time * 45.0).sin() * 0.12;
            }
        }
        Status::Done => opts.gain = 0.55,
        _ => {}
    }

    (view, opts)
}

/// A spawn under way: animation ANIM of avatar A, started at START (`now()`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Spawn {
    pub anim: usize,
    pub start: f32,
}

/// Seconds of the text decode after a spawn.
pub(crate) const REVEAL: f32 = 0.35;

pub(crate) const SPAWN_W: usize = spawn::CW;
pub(crate) const SPAWN_H: usize = spawn::CH;
/// Cell of the 7x4 sprite in the spawn canvas.
pub(crate) const SPAWN_AT: (usize, usize) = (3, 1);

impl Spawn {
    /// A random animation none of TAKEN (the ones playing), starting now.
    pub(crate) fn random_except(taken: &[usize]) -> Spawn {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |elapsed| u64::from(elapsed.subsec_nanos()));
        let count = spawn::count();
        let mut anim = (regi::hash(nanos) * count as f32) as usize % count;

        // the next free one (all taken: any)
        find_unused_animation(taken, count, &mut anim);

        // tests read the screens: a spawn over them would hide the cards
        let start = if cfg!(test) { now() - 1000.0 } else { now() };

        Spawn { anim, start }
    }

    /// The flash after the snap included.
    pub(crate) fn done(&self) -> bool {
        now() - self.start > self.end()
    }

    /// Seconds from START to the end of the flash.
    fn end(&self) -> f32 {
        spawn::timing(self.anim).2 + 0.15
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
    fn target(&self, avatar: &Avatar, status: Status) -> Vec<glyph::Cell> {
        avatar.cells(status, self.start + spawn::timing(self.anim).2)
    }

    /// The 13x6 canvas rows of A (the sprite at `SPAWN_AT`), status S after the snap. None: over.
    pub(crate) fn rows(&self, avatar: &Avatar, status: Status) -> Option<[String; SPAWN_H]> {
        if self.done() {
            return None;
        }

        let live = |_: f32| avatar.cells(status, now());
        let cells = spawn::render(self.anim, &self.target(avatar, status), &live, now() - self.start);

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

#[cfg(test)]
#[path = "avatar_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "families_tests.rs"]
mod families_tests;
