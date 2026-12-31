//! Boneyard game rules. Pure: no clock, network, storage, or global randomness.

mod board;
mod check;
mod deduce;
mod domino;
mod game;
mod generate;
mod json;
mod solve;

pub use board::{Board, BoardError, Cell, Region, Rule};
pub use check::{CheckError, RegionStatus};
pub use deduce::{Conclusion, Deduction, Step, Technique};
pub use domino::{Domino, DominoError, Placement, PlacementError};
pub use game::{Direction, Game, MoveError};
pub use generate::{Difficulty, GENERATOR_VERSION, GenerateError, Puzzle, generate};
pub use json::{FORMAT_VERSION, JsonError};
pub use solve::ValueGrid;

/// The engine's version, taken from its package manifest.
pub fn version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}
