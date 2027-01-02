//! A game two players hold on a server, either shared or raced. The room says
//! who is seated, which moves are taken, what each player may see, and how many
//! changes there have been. Names, tokens, the time, and storage are the
//! server's business and are passed in.

use std::fmt;

use serde::{Deserialize, Serialize};

use crate::save::{PieceData, PuzzleData, hidden, pieces, read, set_out, write};
use crate::{Cell, Difficulty, FogBoard, Game, JsonError, MoveError, Puzzle, RegionStatus};

/// The version written into every stored room.
pub const ROOM_VERSION: u32 = 5;

/// The most players in a room.
pub const SEATS: usize = 2;

/// The longest nickname, in characters.
pub const NAME_LENGTH: usize = 20;

/// How long, in milliseconds, between the second racer sitting down and the
/// start.
pub const COUNTDOWN_MS: u64 = 5_000;

/// Which seat may move a domino of a shared board: the tray is dealt out in
/// turn.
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

/// Who solved a race first, and how long after the start.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Winner {
    pub seat: usize,
    pub ms: u64,
}

/// The version written into every stored ghost.
pub const GHOST_VERSION: u32 = 1;

/// The most progress changes one attempt keeps, so that a domino put down and
/// taken up for ever does not grow a room without end.
const MOST_CHANGES: usize = 500;

/// How many regions were complete from some time after the start.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Change {
    pub ms: u64,
    pub met: usize,
}

/// A finished attempt at a random board, kept to be raced against: who made
/// it, on what board, and the progress it made and when. It holds no dominoes.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Ghost {
    pub name: String,
    pub difficulty: Difficulty,
    pub generator_version: u32,
    pub seed: u64,
    /// In order of time. The last is the solving one.
    pub changes: Vec<Change>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct GhostData {
    version: u32,
    ghost: Ghost,
}

impl Ghost {
    /// How long the attempt took.
    pub fn ms(&self) -> u64 {
        self.changes.last().map_or(0, |change| change.ms)
    }

    /// How many regions were complete this long after the start.
    pub fn met_at(&self, ms: u64) -> usize {
        let past = self.changes.iter().take_while(|change| change.ms <= ms);
        past.last().map_or(0, |change| change.met)
    }

    /// What someone following a link is told before they race: the board is
    /// not named.
    pub fn card(&self) -> GhostCard {
        GhostCard {
            name: self.name.clone(),
            difficulty: self.difficulty,
            ms: self.ms(),
        }
    }

    pub fn to_json(&self) -> String {
        write(&GhostData {
            version: GHOST_VERSION,
            ghost: self.clone(),
        })
    }

    pub fn from_json(text: &str) -> Result<Ghost, JsonError> {
        let ghost = read::<GhostData>(text, GHOST_VERSION)?.ghost;
        if !ghost.is_sound() {
            return Err(JsonError::Damaged("the ghost is wrong"));
        }
        Ok(ghost)
    }

    fn is_sound(&self) -> bool {
        nickname(&self.name).as_ref() == Ok(&self.name)
            && !self.changes.is_empty()
            && in_order(&self.changes)
    }

    /// Whether the attempt was made on this board.
    fn was_on(&self, puzzle: &Puzzle) -> bool {
        (self.seed, self.difficulty, self.generator_version)
            == (puzzle.seed, puzzle.difficulty, puzzle.generator_version)
    }
}

fn in_order(changes: &[Change]) -> bool {
    changes.len() <= MOST_CHANGES && changes.is_sorted_by_key(|change| change.ms)
}

/// A ghost as a link to it describes it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GhostCard {
    pub name: String,
    pub difficulty: Difficulty,
    pub ms: u64,
}

/// What an attempt made alone keeps.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Solo {
    /// The attempt being raced, if one is.
    against: Option<Ghost>,
    /// The progress made so far.
    trail: Vec<Change>,
}

impl Solo {
    /// Notes the progress a move has left, if it has changed.
    fn note(&mut self, game: &Game, ms: u64) {
        let met = completed(game);
        if self.trail.last().map_or(0, |change| change.met) == met {
            return;
        }
        // A full trail forgets its latest, never its first or the newest.
        self.trail.truncate(MOST_CHANGES - 1);
        self.trail.push(Change { ms, met });
    }
}

/// How many regions a board has complete.
fn completed(game: &Game) -> usize {
    (game.statuses().iter())
        .filter(|&&status| status == RegionStatus::Met)
        .count()
}

/// What a race keeps beside its boards.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Race {
    /// Which board of the room this is, from 1.
    round: u32,
    /// When moves are first taken, in the server's milliseconds. None until
    /// both seats are taken.
    starts_at: Option<u64>,
    /// The room's version when each seat's board last changed.
    changed: [u64; SEATS],
    winner: Option<Winner>,
    /// Given when the race has one seat.
    solo: Option<Solo>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Room {
    puzzle: Puzzle,
    /// The shared board, or in a race each seat's own.
    games: Vec<Game>,
    race: Option<Race>,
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
    boards: Vec<BoardData>,
    race: Option<Race>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct BoardData {
    pieces: Vec<PieceData>,
    hidden: Vec<usize>,
}

impl Room {
    /// A shared room with its creator in the first seat, at version 1.
    pub fn new(puzzle: Puzzle, token: String, name: &str) -> Result<Room, RoomError> {
        let game = Game::new(puzzle.board.clone(), puzzle.dominoes.clone());
        Ok(Room {
            puzzle,
            games: vec![game],
            race: None,
            version: 1,
            names: vec![nickname(name)?],
            seats: vec![token],
            world: None,
            pings: Vec::new(),
        })
    }

    /// A room where each player solves the same board alone, against the other.
    pub fn race(puzzle: Puzzle, token: String, name: &str) -> Result<Room, RoomError> {
        let mut room = Room::new(puzzle, token, name)?;
        room.games = vec![room.games[0].clone(); SEATS];
        room.race = Some(Race {
            round: 1,
            starts_at: None,
            changed: [1; SEATS],
            winner: None,
            solo: None,
        });
        Ok(room)
    }

    /// A race run alone, counting down from `now`: against the ghost of an
    /// attempt on the same board, or only against the clock. Solving it makes
    /// a ghost of it.
    pub fn solo(
        puzzle: Puzzle,
        token: String,
        name: &str,
        against: Option<Ghost>,
        now: u64,
    ) -> Result<Room, RoomError> {
        if against.as_ref().is_some_and(|ghost| !ghost.was_on(&puzzle)) {
            return Err(RoomError::OtherBoard);
        }
        let mut room = Room::new(puzzle, token, name)?;
        room.race = Some(Race {
            round: 1,
            starts_at: Some(now.saturating_add(COUNTDOWN_MS)),
            changed: [1; SEATS],
            winner: None,
            solo: Some(Solo {
                against,
                trail: Vec::new(),
            }),
        });
        Ok(room)
    }

    /// The finished attempt of a room run alone, once it is solved.
    pub fn ghost(&self) -> Option<Ghost> {
        let race = self.race.as_ref()?;
        let solo = race.solo.as_ref()?;
        race.winner?;
        Some(Ghost {
            name: self.names[0].clone(),
            difficulty: self.puzzle.difficulty,
            generator_version: self.puzzle.generator_version,
            seed: self.puzzle.seed,
            changes: solo.trail.clone(),
        })
    }

    fn is_alone(&self) -> bool {
        self.race.as_ref().is_some_and(|race| race.solo.is_some())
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
        room.games = vec![Game::fogged(cells, dominoes, &board.fog)];
        room.world = Some(id.to_string());
        Ok(room)
    }

    pub fn version(&self) -> u64 {
        self.version
    }

    /// The board a seat plays on.
    pub fn game(&self, seat: usize) -> &Game {
        &self.games[self.board_of(seat)]
    }

    fn board_of(&self, seat: usize) -> usize {
        // A shared board, and an attempt made alone, have only one.
        seat % self.games.len()
    }

    pub fn is_race(&self) -> bool {
        self.race.is_some()
    }

    /// The generator version and difficulty a rematch is dealt with.
    pub fn dealt_as(&self) -> (u32, Difficulty) {
        (self.puzzle.generator_version, self.puzzle.difficulty)
    }

    /// Which seat a token holds.
    pub fn seat_of(&self, token: &str) -> Option<usize> {
        self.seats.iter().position(|seated| seated == token)
    }

    /// Seats another player, and returns the seat. In a race, filling the last
    /// seat starts the countdown from `now`.
    pub fn join(&mut self, token: String, name: &str, now: u64) -> Result<usize, RoomError> {
        if self.seats.len() >= SEATS || self.is_alone() {
            return Err(RoomError::Full);
        }
        self.names.push(nickname(name)?);
        self.seats.push(token);
        self.version += 1;
        if self.seats.len() == SEATS
            && let Some(race) = &mut self.race
        {
            race.starts_at = Some(now.saturating_add(COUNTDOWN_MS));
            race.changed = [self.version; SEATS];
        }
        Ok(self.seats.len() - 1)
    }

    /// Makes a seated player's move, if it was made against their board as it
    /// is now. A refused move changes nothing, and neither does one with no
    /// effect, so only a real change raises the version. The first move to
    /// solve a racer's board wins the race.
    pub fn apply(
        &mut self,
        token: &str,
        version: u64,
        mv: Move,
        now: u64,
    ) -> Result<(), RoomError> {
        let Some(seat) = self.seat_of(token) else {
            return Err(RoomError::NotSeated);
        };
        let board = self.board_of(seat);
        match &self.race {
            Some(race) => {
                if race.starts_at.is_none_or(|start| now < start) {
                    return Err(RoomError::NotStarted);
                }
                if race.winner.is_some() {
                    return Err(RoomError::Over);
                }
                // The other player's moves are on another board.
                if version < race.changed[seat] || version > self.version {
                    return Err(RoomError::Stale);
                }
            }
            None => {
                // A domino that does not exist is the game's to refuse.
                let domino = mv.domino();
                if domino < self.games[board].dominoes().len() && owner(domino) != seat {
                    return Err(RoomError::NotYours);
                }
                if version != self.version {
                    return Err(RoomError::Stale);
                }
                if self.games[board].is_solved() {
                    return Err(RoomError::Move(MoveError::Solved));
                }
            }
        }
        let mut next = self.games[board].clone();
        mv.make(&mut next).map_err(RoomError::Move)?;
        if next == self.games[board] {
            return Ok(());
        }
        self.version += 1;
        if let Some(race) = &mut self.race {
            race.changed[seat] = self.version;
            if let Some(start) = race.starts_at {
                let ms = now.saturating_sub(start);
                if let Some(solo) = &mut race.solo {
                    solo.note(&next, ms);
                }
                if next.is_solved() {
                    race.winner = Some(Winner { seat, ms });
                }
            }
        }
        self.games[board] = next;
        Ok(())
    }

    /// Deals a finished race's players a new board and counts down again.
    /// `round` is the one the player saw finish, so that two taps at one result
    /// start one rematch.
    pub fn rematch(
        &mut self,
        token: &str,
        round: u32,
        puzzle: Puzzle,
        now: u64,
    ) -> Result<(), RoomError> {
        if self.seat_of(token).is_none() {
            return Err(RoomError::NotSeated);
        }
        // A new board for one player would be a new attempt, in a new room.
        let Some(race) = self.race.as_mut().filter(|race| race.solo.is_none()) else {
            return Err(RoomError::NotRace);
        };
        if round != race.round {
            return Err(RoomError::Round);
        }
        if race.winner.is_none() {
            return Err(RoomError::Running);
        }
        self.version += 1;
        *race = Race {
            round: round.saturating_add(1),
            starts_at: Some(now.saturating_add(COUNTDOWN_MS)),
            changed: [self.version; SEATS],
            winner: None,
            solo: None,
        };
        let game = Game::new(puzzle.board.clone(), puzzle.dominoes.clone());
        self.games = vec![game; SEATS];
        self.puzzle = puzzle;
        Ok(())
    }

    /// Keeps a seated player's ping in place of their last. It is not made
    /// against a version. A solved board, which ends the room, takes none, and
    /// neither does a race.
    pub fn ping(&mut self, token: &str, ping: Ping) -> Result<(), RoomError> {
        let Some(seat) = self.seat_of(token) else {
            return Err(RoomError::NotSeated);
        };
        if self.race.is_some() {
            return Err(RoomError::NoPings);
        }
        if self.games[0].is_solved() {
            return Err(RoomError::Move(MoveError::Solved));
        }
        if ping
            .cell()
            .is_some_and(|at| !self.puzzle.board.contains(at))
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

    /// What the player in `seat` is told at `now`: no tokens and no solution.
    /// A racer sees their own board and how many regions the other has
    /// completed, and never where the other's dominoes are. Until both are
    /// seated a race does not name its board. A ghost's progress is given
    /// whole, for the page to replay against its own clock.
    pub fn view(&self, seat: Option<usize>, now: u64) -> RoomView {
        let race = self.race.as_ref().map(|race| {
            let met = |seat: usize| completed(&self.games[(seat + 1) % SEATS]);
            let solo = race.solo.as_ref();
            RaceView {
                round: race.round,
                starts_in_ms: race.starts_at.map(|start| start.saturating_sub(now)),
                their_met: seat.filter(|_| solo.is_none()).map_or(0, met),
                winner: race.winner,
                alone: solo.is_some(),
                ran_ms: race.starts_at.map_or(0, |start| now.saturating_sub(start)),
                ghost: seat.and(solo).and_then(|solo| solo.against.clone()),
            }
        });
        let hidden_board = race
            .as_ref()
            .is_some_and(|race| race.starts_in_ms.is_none());
        let game = match (&self.race, seat) {
            (None, _) => Some(&self.games[0]),
            (Some(_), seat) => seat.map(|seat| self.game(seat)),
        };
        RoomView {
            version: self.version,
            seed: (!hidden_board).then_some(self.puzzle.seed),
            difficulty: self.puzzle.difficulty,
            generator_version: self.puzzle.generator_version,
            names: self.names.clone(),
            world: self.world.clone(),
            pings: self.pings.clone(),
            pieces: game.map(pieces).unwrap_or_default(),
            hidden: game.map(hidden).unwrap_or_default(),
            solved: match &race {
                Some(race) => race.winner.is_some(),
                None => self.games[0].is_solved(),
            },
            race,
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
            boards: self
                .games
                .iter()
                .map(|game| BoardData {
                    pieces: pieces(game),
                    hidden: hidden(game),
                })
                .collect(),
            race: self.race.clone(),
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
        let both = data.race.as_ref().is_some_and(|race| race.solo.is_none());
        if data.boards.len() != if both { SEATS } else { 1 } {
            return Err(JsonError::Damaged("the boards are wrong"));
        }
        let games = data
            .boards
            .iter()
            .map(|board| {
                set_out(
                    &puzzle.board,
                    &puzzle.dominoes,
                    &board.pieces,
                    &board.hidden,
                )
            })
            .collect::<Result<Vec<_>, _>>()?;
        let fair = |race: &Race| {
            race.round > 0
                && match &race.solo {
                    None => race.starts_at.is_some() == (data.seats.len() == SEATS),
                    Some(solo) => {
                        race.starts_at.is_some()
                            && data.seats.len() == 1
                            && race.round == 1
                            && in_order(&solo.trail)
                            && solo
                                .against
                                .as_ref()
                                .is_none_or(|ghost| ghost.is_sound() && ghost.was_on(&puzzle))
                            && race.winner.is_none_or(|winner| {
                                solo.trail.last().map(|change| change.ms) == Some(winner.ms)
                            })
                    }
                }
                && race.changed.iter().all(|&at| at <= data.revision)
                && race
                    .winner
                    .is_none_or(|winner| games.get(winner.seat).is_some_and(Game::is_solved))
                && data.pings.is_empty()
        };
        if !data.race.as_ref().is_none_or(fair) {
            return Err(JsonError::Damaged("the race is wrong"));
        }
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
            games,
            race: data.race,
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
    /// Not sent for a race that is still waiting for its second player.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seed: Option<u64>,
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
    /// The shared board, or the reader's own in a race.
    pieces: Vec<PieceData>,
    hidden: Vec<usize>,
    /// Whether the board, or the race, is finished.
    pub solved: bool,
    /// Given when the room is a race.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub race: Option<RaceView>,
}

/// A race as one of its players sees it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RaceView {
    pub round: u32,
    /// How long until the start, or 0 once under way. None until both players
    /// are seated. A length and not a time, so a wrong clock does not matter.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub starts_in_ms: Option<u64>,
    /// How many regions the other player has completed.
    pub their_met: usize,
    /// In a race run alone, this is the player's own finish.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub winner: Option<Winner>,
    /// Whether the race has only one seat.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub alone: bool,
    /// How long since the start, so that a reload picks the clock up.
    #[serde(default)]
    pub ran_ms: u64,
    /// The attempt being raced, if one is.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ghost: Option<Ghost>,
}

impl RoomView {
    /// The reader's game, set out on the puzzle this view names.
    pub fn game(&self, puzzle: &Puzzle) -> Result<Game, JsonError> {
        let named = (self.seed, self.difficulty, self.generator_version);
        if named
            != (
                Some(puzzle.seed),
                puzzle.difficulty,
                puzzle.generator_version,
            )
        {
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
    /// What a link to a ghost leads to.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ghost: Option<GhostCard>,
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
    /// A race that is not yet under way.
    NotStarted,
    /// A race that has been won.
    Over,
    /// A rematch asked of a race still being run.
    Running,
    /// A rematch asked of a board that has already been replaced.
    Round,
    /// A rematch asked of a shared room.
    NotRace,
    NoPings,
    /// A ghost of an attempt on some other board.
    OtherBoard,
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
            RoomError::NotStarted => write!(f, "the race has not started"),
            RoomError::Over => write!(f, "the race is over"),
            RoomError::Running => write!(f, "the race is still being run"),
            RoomError::Round => write!(f, "that race has already been rematched"),
            RoomError::NotRace => write!(f, "only a race can be rematched"),
            RoomError::NoPings => write!(f, "racers send no pings"),
            RoomError::OtherBoard => write!(f, "that ghost raced another board"),
            RoomError::Move(error) => write!(f, "{error}"),
        }
    }
}

impl std::error::Error for RoomError {}
