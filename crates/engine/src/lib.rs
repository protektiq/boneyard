//! Boneyard game rules. Pure: no clock, network, storage, or global randomness.

mod board;
mod check;
mod deduce;
mod domino;
mod fog;
mod game;
mod generate;
mod hint;
mod history;
mod json;
mod room;
mod run;
mod save;
mod shape;
mod solve;
mod world;

pub use board::{Board, BoardError, Cell, Region, Rule};
pub use check::{CheckError, RegionStatus};
pub use deduce::{Conclusion, Deduction, Step, Technique};
pub use domino::{Domino, DominoError, Placement, PlacementError};
pub use fog::{Fog, FogError};
pub use game::{Direction, Game, MoveError};
pub use generate::{Difficulty, GENERATOR_VERSION, GenerateError, Puzzle, generate, generate_in};
pub use hint::Hint;
pub use history::History;
pub use json::{FORMAT_VERSION, JsonError};
pub use room::{
    COUNTDOWN_MS, Change, GHOST_VERSION, Ghost, GhostCard, Move, NAME_LENGTH, Ping, Pinged,
    ROOM_VERSION, RaceView, Room, RoomError, RoomReply, RoomView, SEATS, Winner, nickname, owner,
};
pub use run::{
    BuiltBoard, GAINED_LIFTS, Half, OFFERED, Outcome, POWERS, Power, PowerError, RUN_BOARDS,
    RUN_SAVE_VERSION, Run, RunBoard, RunEnd, RunError, STARTING_LIFTS, SavedRun, power_offer,
    run_boards,
};
pub use save::{SAVE_VERSION, SavedGame};
pub use shape::{Outline, OutlineError};
pub use solve::ValueGrid;
pub use world::{FogBoard, Progress, Rating, WORLD_VERSION, World, WorldBoard, WorldError};

/// The engine's version, taken from its package manifest.
pub fn version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}
