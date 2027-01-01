//! A game two players share through a server. The room says who is seated,
//! which moves are taken, and how many changes there have been. Names, tokens,
//! clocks, and storage are the server's business and are passed in.

use std::fmt;

use serde::{Deserialize, Serialize};

use crate::save::{PieceData, PuzzleData, hidden, pieces, read, set_out, write};
use crate::{Cell, Difficulty, Game, JsonError, MoveError, Puzzle};

/// The version written into every stored room.
pub const ROOM_VERSION: u32 = 1;

/// The most players in a room.
pub const SEATS: usize = 2;

/// A change a player asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Move {
    Place { domino: usize, at: Cell },
    Remove { domino: usize },
    Rotate { domino: usize },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Room {
    puzzle: Puzzle,
    game: Game,
    /// Goes up by one with every change.
    version: u64,
    /// Each seated player's secret token, in seat order.
    seats: Vec<String>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct RoomData {
    version: u32,
    revision: u64,
    seats: Vec<String>,
    puzzle: PuzzleData,
    pieces: Vec<PieceData>,
    hidden: Vec<usize>,
}

impl Room {
    /// A room with its creator in the first seat, at version 1.
    pub fn new(puzzle: Puzzle, token: String) -> Room {
        let game = Game::new(puzzle.board.clone(), puzzle.dominoes.clone());
        Room {
            puzzle,
            game,
            version: 1,
            seats: vec![token],
        }
    }

    pub fn version(&self) -> u64 {
        self.version
    }

    pub fn game(&self) -> &Game {
        &self.game
    }

    /// Which seat a token holds.
    pub fn seat_of(&self, token: &str) -> Option<usize> {
        self.seats.iter().position(|seated| seated == token)
    }

    /// Seats another player, and returns the seat.
    pub fn join(&mut self, token: String) -> Result<usize, RoomError> {
        if self.seats.len() >= SEATS {
            return Err(RoomError::Full);
        }
        self.seats.push(token);
        self.version += 1;
        Ok(self.seats.len() - 1)
    }

    /// Makes a seated player's move, if it was made against the room as it is
    /// now. A refused move changes nothing, and neither does one with no
    /// effect, so only a real change raises the version.
    pub fn apply(&mut self, token: &str, version: u64, mv: Move) -> Result<(), RoomError> {
        if self.seat_of(token).is_none() {
            return Err(RoomError::NotSeated);
        }
        if version != self.version {
            return Err(RoomError::Stale);
        }
        if self.game.is_solved() {
            return Err(RoomError::Move(MoveError::Solved));
        }
        let mut next = self.game.clone();
        match mv {
            Move::Place { domino, at } => next.place(domino, at),
            Move::Remove { domino } => next.remove(domino),
            Move::Rotate { domino } => next.rotate(domino),
        }
        .map_err(RoomError::Move)?;
        if next != self.game {
            self.game = next;
            self.version += 1;
        }
        Ok(())
    }

    /// What players are told: no tokens and no solution.
    pub fn view(&self) -> RoomView {
        RoomView {
            version: self.version,
            seed: self.puzzle.seed,
            difficulty: self.puzzle.difficulty,
            generator_version: self.puzzle.generator_version,
            players: self.seats.len(),
            pieces: pieces(&self.game),
            hidden: hidden(&self.game),
            solved: self.game.is_solved(),
        }
    }

    pub fn to_json(&self) -> String {
        write(&RoomData {
            version: ROOM_VERSION,
            revision: self.version,
            seats: self.seats.clone(),
            puzzle: PuzzleData::from(&self.puzzle),
            pieces: pieces(&self.game),
            hidden: hidden(&self.game),
        })
    }

    pub fn from_json(text: &str) -> Result<Room, JsonError> {
        let data: RoomData = read(text, ROOM_VERSION)?;
        if data.seats.is_empty() || data.seats.len() > SEATS {
            return Err(JsonError::Damaged("the seats are wrong"));
        }
        let puzzle = data.puzzle.puzzle()?;
        let game = set_out(&puzzle.board, &puzzle.dominoes, &data.pieces, &data.hidden)?;
        Ok(Room {
            puzzle,
            game,
            version: data.revision,
            seats: data.seats,
        })
    }
}

/// A room as a player sees it. The board is not sent: the seed, difficulty,
/// and generator version build the same one anywhere.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoomView {
    pub version: u64,
    pub seed: u64,
    pub difficulty: Difficulty,
    pub generator_version: u32,
    pub players: usize,
    pieces: Vec<PieceData>,
    hidden: Vec<usize>,
    pub solved: bool,
}

impl RoomView {
    /// The shared game, set out on the puzzle this view names.
    pub fn game(&self, puzzle: &Puzzle) -> Result<Game, JsonError> {
        let named = (self.seed, self.difficulty, self.generator_version);
        if named != (puzzle.seed, puzzle.difficulty, puzzle.generator_version) {
            return Err(JsonError::Damaged("another puzzle's room"));
        }
        set_out(&puzzle.board, &puzzle.dominoes, &self.pieces, &self.hidden)
    }
}

/// The body of every answer from the room service. Only what applies is sent.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoomReply {
    /// The new room's ID, which is what a link to it holds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    /// The secret that makes later moves come from this seat.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub token: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seat: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub room: Option<RoomView>,
    /// The room is still at the version the reader has.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub unchanged: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

/// Why a room refused a change.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RoomError {
    Full,
    NotSeated,
    /// The move was made against another version of the room.
    Stale,
    Move(MoveError),
}

impl fmt::Display for RoomError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            RoomError::Full => write!(f, "the room is full"),
            RoomError::NotSeated => write!(f, "you are not seated in this room"),
            RoomError::Stale => write!(f, "the room has changed since you last read it"),
            RoomError::Move(error) => write!(f, "{error}"),
        }
    }
}

impl std::error::Error for RoomError {}
