//! What is being played on the table: a board of its own, which can be undone,
//! the current board of a run, where moves cost lifts, or a board shared with a
//! friend, where the room has the last word.

use engine::{Cell, Game, Hint, History, Outcome, Run};

#[derive(Clone)]
pub enum Play {
    Free(History),
    Run(Box<Run>),
    Shared(Game),
}

/// A move of one domino.
#[derive(Clone, Copy)]
pub enum Move {
    Turn,
    Place(Cell),
    Lift,
}

impl Move {
    /// The same move as a room hears it.
    pub fn of(self, domino: usize) -> engine::Move {
        match self {
            Move::Turn => engine::Move::Rotate { domino },
            Move::Place(at) => engine::Move::Place { domino, at },
            Move::Lift => engine::Move::Remove { domino },
        }
    }
}

/// What a move did.
#[derive(Clone, Copy, PartialEq)]
pub enum Made {
    Moved,
    SpentLift,
    /// It needed a lift and none was left, so the run is over.
    RunOver,
}

impl Play {
    pub fn game(&self) -> &Game {
        match self {
            Play::Free(history) => history.game(),
            Play::Run(run) => run.game(),
            Play::Shared(game) => game,
        }
    }

    /// Whether no move can be made any more.
    pub fn over(&self) -> bool {
        let ended = matches!(self, Play::Run(run) if run.end().is_some());
        ended || self.game().is_solved()
    }

    pub fn is_locked(&self, index: usize) -> bool {
        matches!(self, Play::Run(run) if run.is_locked(index))
    }

    /// The engine's hint. In a run it costs a lift, and a refusal says why.
    pub fn hint(&mut self) -> Result<Hint, String> {
        match self {
            Play::Free(_) | Play::Shared(_) => self
                .game()
                .hint()
                .ok_or_else(|| "There is no hint for this board".to_string()),
            Play::Run(run) => run.hint().map_err(|error| {
                let words = error.to_string();
                // Refusals are lower case, to go inside a sentence.
                let mut letters = words.chars();
                let first = letters.next().map(|letter| letter.to_ascii_uppercase());
                first.into_iter().chain(letters).collect()
            }),
        }
    }

    /// Makes the move, if the engine allows it and it changes something.
    pub fn make(&mut self, index: usize, step: Move) -> Option<Made> {
        match self {
            Play::Free(history) => {
                let moved = history.act(|game| match step {
                    Move::Turn => game.rotate(index),
                    Move::Place(at) => game.place(index, at),
                    Move::Lift => game.remove(index),
                });
                (moved == Ok(true)).then_some(Made::Moved)
            }
            Play::Shared(game) => {
                if game.is_solved() {
                    return None;
                }
                let before = game.clone();
                step.of(index).make(game).ok()?;
                (*game != before).then_some(Made::Moved)
            }
            Play::Run(run) => {
                let outcome = match step {
                    Move::Turn => run.rotate(index),
                    Move::Place(at) => run.place(index, at),
                    Move::Lift => run.remove(index),
                };
                match outcome.ok()? {
                    Outcome::Unchanged => None,
                    Outcome::Free => Some(Made::Moved),
                    Outcome::Lifted => Some(Made::SpentLift),
                    Outcome::OutOfLifts => Some(Made::RunOver),
                }
            }
        }
    }
}
