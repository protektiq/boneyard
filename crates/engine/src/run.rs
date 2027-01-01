//! Locks and lifts. In a run a domino locks when the next one is placed, and
//! changing a locked domino costs a lift. There is no undo or reset, which
//! would take a move back for free.

use std::fmt;

use crate::{Cell, Game, MoveError};

/// The lifts a run starts with.
pub const STARTING_LIFTS: u32 = 10;

/// A board being played in a run.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Run {
    game: Game,
    /// The only domino on the board that is not locked.
    newest: Option<usize>,
    lifts: u32,
    end: Option<RunEnd>,
}

impl Run {
    pub fn new(game: Game) -> Run {
        Run {
            game,
            newest: None,
            lifts: STARTING_LIFTS,
            end: None,
        }
    }

    pub fn game(&self) -> &Game {
        &self.game
    }

    pub fn lifts(&self) -> u32 {
        self.lifts
    }

    /// Why the run ended, or `None` while it goes on.
    pub fn end(&self) -> Option<RunEnd> {
        self.end
    }

    /// Whether changing this domino would cost a lift.
    pub fn is_locked(&self, index: usize) -> bool {
        self.game.placement(index).is_some() && self.newest != Some(index)
    }

    /// [`Game::place`], at the cost of a lift if the domino is locked.
    pub fn place(&mut self, index: usize, at: Cell) -> Result<Outcome, RunError> {
        self.act(index, |game| game.place(index, at))
    }

    /// [`Game::rotate`], at the cost of a lift if the domino is locked.
    pub fn rotate(&mut self, index: usize) -> Result<Outcome, RunError> {
        self.act(index, |game| game.rotate(index))
    }

    /// [`Game::remove`], at the cost of a lift if the domino is locked.
    pub fn remove(&mut self, index: usize) -> Result<Outcome, RunError> {
        self.act(index, |game| game.remove(index))
    }

    /// Ends the run. Returns false if it had already ended.
    pub fn give_up(&mut self) -> bool {
        if self.end.is_some() {
            return false;
        }
        self.end = Some(RunEnd::GaveUp);
        true
    }

    /// Makes a move of one domino. Only a move that could be made and would
    /// change something costs anything or can end the run.
    fn act(
        &mut self,
        index: usize,
        step: impl FnOnce(&mut Game) -> Result<(), MoveError>,
    ) -> Result<Outcome, RunError> {
        if self.end.is_some() {
            return Err(RunError::Over);
        }
        if self.game.is_solved() {
            return Err(RunError::Move(MoveError::Solved));
        }
        let mut next = self.game.clone();
        step(&mut next).map_err(RunError::Move)?;
        if next == self.game {
            return Ok(Outcome::Unchanged);
        }
        let outcome = if self.is_locked(index) {
            let Some(left) = self.lifts.checked_sub(1) else {
                self.end = Some(RunEnd::OutOfLifts);
                return Ok(Outcome::OutOfLifts);
            };
            self.lifts = left;
            Outcome::Lifted
        } else {
            Outcome::Free
        };
        self.game = next;
        if self.game.placement(index).is_some() {
            self.newest = Some(index);
        } else if self.newest == Some(index) {
            self.newest = None;
        }
        Ok(outcome)
    }
}

/// What a move that was not refused did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// The domino was already that way.
    Unchanged,
    /// Moved at no cost.
    Free,
    /// A locked domino moved, and a lift was spent.
    Lifted,
    /// The move needed a lift and none was left: nothing moved and the run is
    /// over.
    OutOfLifts,
}

/// How a run ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RunEnd {
    GaveUp,
    OutOfLifts,
}

/// Why a move in a run was refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RunError {
    /// The run has ended.
    Over,
    Move(MoveError),
}

impl fmt::Display for RunError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            RunError::Over => write!(f, "the run is over"),
            RunError::Move(error) => error.fmt(f),
        }
    }
}

impl std::error::Error for RunError {}
