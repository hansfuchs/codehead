//! Lab only: the zoom share per shape (fit_table.rs, made by `just lab fit`), so no shape leaves
//! the 7x4 box while it moves. A catalog longer than the table: 1 (run `just lab fit`).

#[path = "fit_table.rs"]
mod table;

pub fn geo(i: usize) -> f32 {
    table::GEO.get(i).copied().unwrap_or(1.0)
}

pub fn solid(k: usize) -> f32 {
    table::SOLIDS.get(k).copied().unwrap_or(1.0)
}
