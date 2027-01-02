//! A game two players share through a server. The room says who is seated,
//! whose each domino is, which moves are taken, and how many changes there have
//! been. Names, tokens, clocks, and storage are the server's business and are
//! passed in.

use std::fmt;

use serde::{Deserialize, Serialize};

use crate::save::{PieceData, PuzzleData, hidden, pieces, read, set_out, write};
use crate::{Cell, Difficulty, FogBoard, Game, JsonError, MoveError, Puzzle};

/// The version written into every stored room.
pub const ROOM_VERSION: u32 = 3;

/// The most players in a room.
pub const SEATS: usize = 2;

/// The longest nickname, in characters.
pub const NAME_LENGTH: usize = 20;

/// Which seat may move a domino: the tray is dealt out in turn.
pub fn owner(domino: usize) -> usize {
    domino % SEATS
}

/// Something one player says to the other.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Ping {
    /// "Look here."
    Look(Cell),
    /// "I need this cell."
    Need(Cell),
    YourTurn,
    Nice,
}

impl Ping {
    /// The cell it points at, if it points.
    pub fn cell(self) -> Option<Cell> {
        match self {
            Ping::Look(at) | Ping::Need(at) => Some(at),
            Ping::YourTurn | Ping::Nice => None,
        }
    }
}

/// A seat's latest ping.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Pinged {
    pub seat: usize,
    /// The room's version once it was sent, which tells one from the next.
    pub number: u64,
    pub ping: Ping,
}

/// A nickname as it is kept: trimmed, not empty, not too long, and with no
/// control characters.
pub fn nickname(text: &str) -> Result<String, RoomError> {
    let name = text.trim();
    let length = name.chars().count();
    if length == 0 || length > NAME_LENGTH || name.chars().any(char::is_control) {
        return Err(RoomError::Name);
    }
    Ok(name.to_string())
}

/// A change a player asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Move {
    Place { domino: usize, at: Cell },
    Remove { domino: usize },
    Rotate { domino: usize },
}

impl Move {
    /// The domino it moves.
    pub fn domino(self) -> usize {
        match self {
            Move::Place { domino, .. } | Move::Remove { domino } | Move::Rotate { domino } => {
                domino
            }
        }
    }

    /// Makes the move on a game, if the game allows it.
    pub fn make(self, game: &mut Game) -> Result<(), MoveError> {
        match self {
            Move::Place { domino, at } => game.place(domino, at),
            Move::Remove { domino } => game.remove(domino),
            Move::Rotate { domino } => game.rotate(domino),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Room {
    puzzle: Puzzle,
    game: Game,
    /// Goes up by one with every change.
    version: u64,
    /// Each seated player's secret token, in seat order.
    seats: Vec<String>,
    /// Their nicknames, in the same order.
    names: Vec<String>,
    /// The world board being played, or none for a random one.
    world: Option<String>,
    /// Each seat's latest ping, oldest first.
    pings: Vec<Pinged>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct RoomData {
    version: u32,
    revision: u64,
    seats: Vec<String>,
    names: Vec<String>,
    world: Option<String>,
    pings: Vec<Pinged>,
    puzzle: PuzzleData,
    pieces: Vec<PieceData>,
    hidden: Vec<usize>,
}

impl Room {
    /// A room with its creator in the first seat, at version 1.
    pub fn new(puzzle: Puzzle, token: String, name: &str) -> Result<Room, RoomError> {
        let game = Game::new(puzzle.board.clone(), puzzle.dominoes.clone());
        Ok(Room {
            puzzle,
            game,
            version: 1,
            names: vec![nickname(name)?],
            seats: vec![token],
            world: None,
            pings: Vec::new(),
        })
    }

    /// [`Room::new`] on a world's board, in its fog. `id` is the board's.
    pub fn in_world(
        id: &str,
        board: &FogBoard,
        token: String,
        name: &str,
    ) -> Result<Room, RoomError> {
        let mut room = Room::new(board.puzzle.clone(), token, name)?;
        let (cells, dominoes) = (board.puzzle.board.clone(), board.puzzle.dominoes.clone());
        room.game = Game::fogged(cells, dominoes, &board.fog);
        room.world = Some(id.to_string());
        Ok(room)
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
    pub fn join(&mut self, token: String, name: &str) -> Result<usize, RoomError> {
        if self.seats.len() >= SEATS {
            return Err(RoomError::Full);
        }
        self.names.push(nickname(name)?);
        self.seats.push(token);
        self.version += 1;
        Ok(self.seats.len() - 1)
    }

    /// Makes a seated player's move, if it was made against the room as it is
    /// now. A refused move changes nothing, and neither does one with no
    /// effect, so only a real change raises the version.
    pub fn apply(&mut self, token: &str, version: u64, mv: Move) -> Result<(), RoomError> {
        let Some(seat) = self.seat_of(token) else {
            return Err(RoomError::NotSeated);
        };
        // A domino that does not exist is the game's to refuse.
        let domino = mv.domino();
        if domino < self.game.dominoes().len() && owner(domino) != seat {
            return Err(RoomError::NotYours);
        }
        if version != self.version {
            return Err(RoomError::Stale);
        }
        if self.game.is_solved() {
            return Err(RoomError::Move(MoveError::Solved));
        }
        let mut next = self.game.clone();
        mv.make(&mut next).map_err(RoomError::Move)?;
        if next != self.game {
            self.game = next;
            self.version += 1;
        }
        Ok(())
    }

    /// Keeps a seated player's ping in place of their last. It is not made
    /// against a version, and a solved board, which ends the room, takes none.
    pub fn ping(&mut self, token: &str, ping: Ping) -> Result<(), RoomError> {
        let Some(seat) = self.seat_of(token) else {
            return Err(RoomError::NotSeated);
        };
        if self.game.is_solved() {
            return Err(RoomError::Move(MoveError::Solved));
        }
        if ping
            .cell()
            .is_some_and(|at| !self.game.board().contains(at))
        {
            return Err(RoomError::Move(MoveError::OffBoard));
        }
        self.version += 1;
        self.pings.retain(|sent| sent.seat != seat);
        self.pings.push(Pinged {
            seat,
            number: self.version,
            ping,
        });
        Ok(())
    }

    /// What players are told: no tokens and no solution.
    pub fn view(&self) -> RoomView {
        RoomView {
            version: self.version,
            seed: self.puzzle.seed,
            difficulty: self.puzzle.difficulty,
            generator_version: self.puzzle.generator_version,
            names: self.names.clone(),
            world: self.world.clone(),
            pings: self.pings.clone(),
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
            names: self.names.clone(),
            world: self.world.clone(),
            pings: self.pings.clone(),
            puzzle: PuzzleData::from(&self.puzzle),
            pieces: pieces(&self.game),
            hidden: hidden(&self.game),
        })
    }

    pub fn from_json(text: &str) -> Result<Room, JsonError> {
        let data: RoomData = read(text, ROOM_VERSION)?;
        let named = data.names.len() == data.seats.len()
            && data
                .names
                .iter()
                .all(|name| nickname(name).as_ref() == Ok(name));
        if data.seats.is_empty() || data.seats.len() > SEATS || !named {
            return Err(JsonError::Damaged("the seats are wrong"));
        }
        let puzzle = data.puzzle.puzzle()?;
        let game = set_out(&puzzle.board, &puzzle.dominoes, &data.pieces, &data.hidden)?;
        let sent = |(at, sent): (usize, &Pinged)| {
            sent.seat < data.seats.len()
                && sent.number <= data.revision
                && sent.ping.cell().is_none_or(|at| puzzle.board.contains(at))
                && data.pings[..at].iter().all(|other| other.seat != sent.seat)
        };
        if !data.pings.iter().enumerate().all(sent) {
            return Err(JsonError::Damaged("the pings are wrong"));
        }
        Ok(Room {
            puzzle,
            game,
            version: data.revision,
            seats: data.seats,
            names: data.names,
            world: data.world,
            pings: data.pings,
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
    /// The seated players' nicknames, in seat order.
    pub names: Vec<String>,
    /// The world board being played. Its ID builds it, fog and all.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub world: Option<String>,
    /// Each seat's latest ping, oldest first.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pings: Vec<Pinged>,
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

impl RoomReply {
    pub fn from_json(text: &str) -> Result<RoomReply, JsonError> {
        serde_json::from_str(text).map_err(|error| JsonError::Syntax(error.to_string()))
    }
}

/// Why a room refused a change.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RoomError {
    Full,
    NotSeated,
    /// The domino is the other player's.
    NotYours,
    /// The move was made against another version of the room.
    Stale,
    /// A nickname that is empty, too long, or not plain text.
    Name,
    Move(MoveError),
}

impl fmt::Display for RoomError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            RoomError::Full => write!(f, "the room is full"),
            RoomError::NotSeated => write!(f, "you are not seated in this room"),
            RoomError::NotYours => write!(f, "that domino is your partner's"),
            RoomError::Stale => write!(f, "the room has changed since you last read it"),
            RoomError::Name => write!(f, "a nickname is 1 to {NAME_LENGTH} characters"),
            RoomError::Move(error) => write!(f, "{error}"),
        }
    }
}

impl std::error::Error for RoomError {}
