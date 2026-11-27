//! Space bases: stars and bodies (`space_bodies.rs`), galaxies (`galaxy.rs`), craft and aliens
//! (`space_craft.rs`). Read at 7x4: a clear silhouette first; thin parts (jets, booms, rings)
//! ≥ 0.07 thick.

#[path = "space_bodies.rs"]
mod bodies;
#[path = "space_craft.rs"]
mod craft;
#[path = "galaxy.rs"]
mod galaxy;

use super::sdf::Vector;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Space {
    BlackHole,
    Pulsar,
    Wormhole,
    Atom,
    Supernova,
    Sun,
    MilkyWay,
    Asteroid,
    Moon,
    BinaryStar,
    Quasar,
    Satellite,
    DysonRings,
    Orrery,
    GasGiant,
    Magnetar,
    RadioDish,
    Lander,
    Capsule,
    Sparkle,
    Eclipse,
    DomeBase,
    PlanetMoon,
    /// A galaxy type (`galaxy::GALAXIES`), its disk turning in place.
    Galaxy(u8),
    Ufo,
    UfoBeam,
    GreyHead,
    Mothership,
    NewMoon,
    NewMoonShine,
}

impl Space {
    pub(crate) fn name(self) -> &'static str {
        match self {
            Space::BlackHole => "black hole",
            Space::Pulsar => "pulsar",
            Space::Wormhole => "wormhole",
            Space::Atom => "atom",
            Space::Supernova => "supernova",
            Space::Sun => "sun, flares",
            Space::MilkyWay => "milky way",
            Space::Asteroid => "asteroid",
            Space::Moon => "cratered moon",
            Space::BinaryStar => "binary star",
            Space::Quasar => "quasar",
            Space::Satellite => "satellite",
            Space::DysonRings => "dyson rings",
            Space::Orrery => "orrery",
            Space::GasGiant => "gas giant",
            Space::Magnetar => "magnetar",
            Space::RadioDish => "radio dish",
            Space::Lander => "lander",
            Space::Capsule => "capsule",
            Space::Sparkle => "twinkling star",
            Space::Eclipse => "eclipse corona",
            Space::DomeBase => "lunar base",
            Space::PlanetMoon => "planet and moon",
            Space::Galaxy(kind) => galaxy::name(kind),
            Space::Ufo => "ufo",
            Space::UfoBeam => "ufo, tractor beam",
            Space::GreyHead => "grey alien",
            Space::Mothership => "mothership",
            Space::NewMoon => "new moon",
            Space::NewMoonShine => "new moon, earthshine",
        }
    }

    /// Distance at POINT, time TIME.
    pub(crate) fn dist(self, point: Vector, time: f32) -> f32 {
        match self {
            Space::Galaxy(kind) => galaxy::dist(kind, point, time),
            Space::Satellite
            | Space::RadioDish
            | Space::Lander
            | Space::Capsule
            | Space::DomeBase
            | Space::Ufo
            | Space::UfoBeam
            | Space::GreyHead
            | Space::Mothership => craft::dist(self, point, time),
            _ => bodies::dist(self, point, time),
        }
    }

    /// Stars past the ends of a galaxy's arms (and its halo): sparse points in object space at
    /// time TIME, drawn as single dots over the shape. Empty: 0 trail.
    pub(crate) fn trail(self, time: f32) -> Vec<Vector> {
        match self {
            Space::MilkyWay => galaxy::milky_way_trail(time),
            Space::Galaxy(kind) => galaxy::trail(kind, time),
            _ => Vec::new(),
        }
    }
}
