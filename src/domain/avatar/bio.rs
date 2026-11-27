//! Bio bases: microbes and cells (`bio_cells.rs`), sea life, plants and organs (`bio_life.rs`).
//! Read at 7x4: a clear silhouette first, inner detail only where it is ≥ 1 dot thick.

#[path = "bio_cells.rs"]
mod cells;
#[path = "bio_life.rs"]
mod life;

use super::regi::hash;
use super::sdf::Vector;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Bio {
    Dna,
    DnaTight,
    Virus,
    Phage,
    Jellyfish,
    Mitosis,
    Neuron,
    Mycelium,
    MyceliumMushroom,
    Coral,
    BloodCell,
    Antibody,
    Bacillus,
    Spirillum,
    Amoeba,
    Tardigrade,
    Urchin,
    Anemone,
    Octopus,
    Tree,
    Leaf,
    Dandelion,
    Morula,
    Chromosome,
    Adenovirus,
    Mitochondrion,
    Diatom,
    Cocci,
    PollenGrain,
    PineCone,
    Brain,
    Heart,
    LotusPod,
    Honeycomb,
    Volvox,
}

impl Bio {
    pub(crate) fn name(self) -> &'static str {
        match self {
            Bio::Dna => "dna helix",
            Bio::DnaTight => "dna helix, tight",
            Bio::Virus => "virus",
            Bio::Phage => "bacteriophage",
            Bio::Jellyfish => "jellyfish",
            Bio::Mitosis => "mitosis",
            Bio::Neuron => "neuron",
            Bio::Mycelium => "mycelium",
            Bio::MyceliumMushroom => "mushroom on mycelium",
            Bio::Coral => "staghorn coral",
            Bio::BloodCell => "red blood cell",
            Bio::Antibody => "antibody",
            Bio::Bacillus => "bacillus",
            Bio::Spirillum => "spirillum",
            Bio::Amoeba => "amoeba",
            Bio::Tardigrade => "tardigrade",
            Bio::Urchin => "sea urchin",
            Bio::Anemone => "sea anemone",
            Bio::Octopus => "octopus",
            Bio::Tree => "tree",
            Bio::Leaf => "leaf",
            Bio::Dandelion => "dandelion clock",
            Bio::Morula => "morula",
            Bio::Chromosome => "chromosome",
            Bio::Adenovirus => "adenovirus",
            Bio::Mitochondrion => "mitochondrion",
            Bio::Diatom => "diatom",
            Bio::Cocci => "staphylococci",
            Bio::PollenGrain => "pollen grain",
            Bio::PineCone => "pine cone",
            Bio::Brain => "brain",
            Bio::Heart => "heart",
            Bio::LotusPod => "lotus seed pod",
            Bio::Honeycomb => "honeycomb",
            Bio::Volvox => "volvox colony",
        }
    }

    /// Distance at POINT, time TIME.
    pub(crate) fn dist(self, point: Vector, time: f32) -> f32 {
        match self {
            Bio::Dna => cells::dna(point, time, 3.2),
            Bio::DnaTight => cells::dna(point, time, 4.6),
            Bio::Virus => cells::virus(point),
            Bio::Phage => cells::phage(point),
            Bio::Mitosis => cells::mitosis(point, time),
            Bio::Neuron => cells::neuron(point),
            Bio::Mycelium => cells::mycelium(point, time),
            Bio::BloodCell => cells::blood_cell(point),
            Bio::Antibody => cells::antibody(point),
            Bio::Bacillus => cells::bacillus(point, time),
            Bio::Spirillum => cells::spirillum(point, time),
            Bio::Amoeba => cells::amoeba(point, time),
            Bio::Morula => cells::morula(point, time),
            Bio::Chromosome => cells::chromosome(point, time),
            Bio::Adenovirus => cells::adenovirus(point),
            Bio::Mitochondrion => cells::mitochondrion(point),
            Bio::Diatom => cells::diatom(point, time),
            Bio::Cocci => cells::cocci(point, time),
            Bio::PollenGrain => cells::pollen(point),
            Bio::Volvox => cells::volvox(point, time),
            _ => life::dist(self, point, time),
        }
    }
}

/// A branching tree of tubes: (start, end, radius).
pub(crate) type Branches = Vec<(Vector, Vector, f32)>;

/// 1 branch from START along DIRECTION, LENGTH long, then 2 children per level (DEPTH levels),
/// each 0.68x as long, 0.78x as thick, bent apart by SPREAD (SEED: the jitter).
pub(crate) struct Branch {
    pub start: Vector,
    pub direction: Vector,
    pub length: f32,
    pub radius: f32,
    pub depth: u32,
    pub spread: f32,
    pub seed: u64,
}

pub(crate) fn grow(out: &mut Branches, branch: &Branch) {
    let end = branch.start + branch.direction * branch.length;

    out.push((branch.start, end, branch.radius));

    if branch.depth == 0 {
        return;
    }

    for child in 0..2u64 {
        let seed = branch.seed * 7 + child * 131 + u64::from(branch.depth) * 17;
        let jitter = Vector(hash(seed) - 0.5, hash(seed + 1) - 0.5, hash(seed + 2) - 0.5) * (2.0 * branch.spread);

        // apart: each child bends away from the other, across the parent (an upright one too)
        let side = if child == 0 { 1.0 } else { -1.0 };

        let axis = if branch.depth.is_multiple_of(2) {
            Vector(0.0, 0.0, 1.0)
        } else {
            Vector(1.0, 0.0, 0.0)
        };

        let dir = branch.direction;
        let across = Vector(
            dir.1 * axis.2 - dir.2 * axis.1,
            dir.2 * axis.0 - dir.0 * axis.2,
            dir.0 * axis.1 - dir.1 * axis.0,
        );
        let bend = across.norm() * (side * branch.spread * 1.4);

        grow(
            out,
            &Branch {
                start: end,
                direction: (dir + jitter + bend).norm(),
                length: branch.length * 0.68,
                radius: branch.radius * 0.78,
                depth: branch.depth - 1,
                spread: branch.spread,
                seed,
            },
        );
    }
}
