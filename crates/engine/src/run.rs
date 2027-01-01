//! Runs. A run seed names eight boards of rising difficulty, some in fog,
//! ending in a shaped boss. The same seed and generator version give the same
//! run on every machine.
//!
//! A domino locks when the next one is placed, and changing a locked domino
//! costs a lift. Lifts carry from board to board. There is no undo or reset,
//! which would take a move back for free. Each solved board but the last
//! offers a choice of [`powers`].

mod powers;
mod save;

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use rand_chacha::ChaCha8Rng;
use rand_chacha::rand_core::{Rng, SeedableRng};
use serde::{Deserialize, Serialize};

use crate::{
    Cell, Difficulty, Domino, Fog, GENERATOR_VERSION, Game, GenerateError, Hint, MoveError,
    Outline, Puzzle, SavedGame, generate, generate_in,
};

pub use powers::{GAINED_LIFTS, Half, OFFERED, POWERS, Power, PowerError, power_offer};
pub use save::{RUN_SAVE_VERSION, SavedRun};

/// The lifts a run starts with.
pub const STARTING_LIFTS: u32 = 10;

/// The boards in a run, the boss included.
pub const RUN_BOARDS: u32 = 8;

/// The difficulty of each board, and whether it is in fog. The last is the
/// boss.
const LAYOUT: [(Difficulty, bool); RUN_BOARDS as usize] = [
    (Difficulty::Easy, false),
    (Difficulty::Easy, false),
    (Difficulty::Medium, false),
    (Difficulty::Medium, false),
    (Difficulty::Medium, true),
    (Difficulty::Hard, false),
    (Difficulty::Hard, true),
    (Difficulty::Hard, true),
];

/// A ribcage of 15 dominoes, one more than a Hard board. It is narrow all over,
/// so nearly every seed gives a board inside it.
const BOSS: &str = "
    ..##..
    ######
    ..##..
    ######
    ..##..
    ######
    ..##..
    .####.
";

/// How many seeds to try for the boss. Few fail.
const BOSS_SEEDS: u32 = 8;

/// The first version whose boards can be shaped and fogged fairly.
const FIRST_RUN_VERSION: u32 = 2;

/// Streams of their own, apart from those boards and fog are drawn from.
const BOARD_STREAM: u64 = 32;
const RETRY_STREAM: u64 = 33;

/// One board of a run, before it is generated.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RunBoard {
    pub difficulty: Difficulty,
    pub seed: u64,
    pub generator_version: u32,
    pub fogged: bool,
    pub boss: bool,
}

/// The boards of the run a seed names, in order. Cheap: no board is generated
/// until [`RunBoard::build`].
pub fn run_boards(seed: u64, generator_version: u32) -> Result<Vec<RunBoard>, GenerateError> {
    if !(FIRST_RUN_VERSION..=GENERATOR_VERSION).contains(&generator_version) {
        return Err(GenerateError::Version(generator_version));
    }
    let mut rng = ChaCha8Rng::seed_from_u64(seed);
    rng.set_stream(BOARD_STREAM);
    let boards = (1..)
        .zip(LAYOUT)
        .map(|(number, (difficulty, fogged))| RunBoard {
            difficulty,
            seed: rng.next_u64(),
            generator_version,
            fogged,
            boss: number == RUN_BOARDS,
        });
    Ok(boards.collect())
}

/// A run's board, ready to play.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BuiltBoard {
    pub puzzle: Puzzle,
    pub fog: Option<Fog>,
}

impl BuiltBoard {
    /// A new game on this board.
    pub fn game(&self) -> Game {
        let (board, dominoes) = (self.puzzle.board.clone(), self.puzzle.dominoes.clone());
        match &self.fog {
            Some(fog) => Game::fogged(board, dominoes, fog),
            None => Game::new(board, dominoes),
        }
    }

    /// The board as the app passes it around: untouched, in its fog.
    pub fn saved(&self) -> SavedGame {
        SavedGame::untouched(self.puzzle.clone(), self.game())
    }
}

impl RunBoard {
    /// Generates the board, and its fog if it has any. This runs the solver
    /// many times, and the boss can take seconds.
    pub fn build(&self) -> Result<BuiltBoard, GenerateError> {
        let puzzle = if self.boss {
            self.boss_puzzle()?
        } else {
            generate(self.seed, self.difficulty, self.generator_version)?
        };
        // From version 2 logic finishes every board, so a fair fog exists.
        let fog = if self.fogged { puzzle.fog() } else { None };
        Ok(BuiltBoard { puzzle, fog })
    }

    /// The board inside [`BOSS`] for this seed, or for the first seed drawn
    /// from it that gives one.
    fn boss_puzzle(&self) -> Result<Puzzle, GenerateError> {
        let outline = Outline::parse(BOSS).expect("the boss outline can be tiled");
        let mut rng = ChaCha8Rng::seed_from_u64(self.seed);
        rng.set_stream(RETRY_STREAM);
        let mut seed = self.seed;
        let mut tried = 1;
        loop {
            match generate_in(&outline, seed, self.difficulty, self.generator_version) {
                Err(GenerateError::NoBoard { .. }) if tried < BOSS_SEEDS => {
                    seed = rng.next_u64();
                    tried += 1;
                }
                result => return result,
            }
        }
    }
}

/// A run being played: its current board and what carries between boards.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Run {
    seed: u64,
    game: Game,
    /// The domino that has not locked yet.
    newest: Option<usize>,
    /// Dominoes an unlock has freed and that have not moved since.
    freed: BTreeSet<usize>,
    /// What each swapped domino on this board showed to begin with.
    swapped: BTreeMap<usize, Domino>,
    /// How many of each power are held.
    held: BTreeMap<Power, u32>,
    /// Whether this board's power has been chosen.
    chosen: bool,
    lifts: u32,
    /// Which board of the run this is, from 1.
    number: u32,
    /// How many boards it takes to win.
    length: u32,
    end: Option<RunEnd>,
}

impl Run {
    /// Starts a run on its first board. The seed decides which powers are
    /// offered, as it decides the boards in [`run_boards`].
    pub fn new(seed: u64, game: Game) -> Run {
        Run::short(seed, game, RUN_BOARDS)
    }

    /// A run that is won after the first `length` boards, for trying the run
    /// screens without playing all of them.
    pub fn short(seed: u64, game: Game, length: u32) -> Run {
        Run {
            seed,
            game,
            newest: None,
            freed: BTreeSet::new(),
            swapped: BTreeMap::new(),
            held: BTreeMap::new(),
            chosen: false,
            number: 1,
            length: length.clamp(1, RUN_BOARDS),
            lifts: STARTING_LIFTS,
            end: None,
        }
    }

    pub fn game(&self) -> &Game {
        &self.game
    }

    pub fn seed(&self) -> u64 {
        self.seed
    }

    /// How many boards it takes to win.
    pub fn length(&self) -> u32 {
        self.length
    }

    /// Which board this is, from 1 to [`Run::length`].
    pub fn board_number(&self) -> u32 {
        self.number
    }

    /// Goes on to the next board once this one is solved and its power
    /// chosen, keeping the lifts and powers.
    pub fn next_board(&mut self, game: Game) -> Result<(), RunError> {
        if self.end.is_some() {
            return Err(RunError::Over);
        }
        if !self.game.is_solved() {
            return Err(RunError::NotSolved);
        }
        if !self.chosen {
            return Err(RunError::NotChosen);
        }
        self.game = game;
        self.newest = None;
        self.freed.clear();
        self.swapped.clear();
        self.chosen = false;
        self.number += 1;
        Ok(())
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
        self.game.placement(index).is_some()
            && self.newest != Some(index)
            && !self.freed.contains(&index)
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

    /// [`Game::hint`] at the cost of a lift. With none left it is refused, and
    /// the run goes on. A swap that has left no answer is pointed at first.
    pub fn hint(&mut self) -> Result<Hint, RunError> {
        if self.end.is_some() {
            return Err(RunError::Over);
        }
        if self.game.is_solved() {
            return Err(RunError::Move(MoveError::Solved));
        }
        let left = self.lifts.checked_sub(1).ok_or(RunError::NoLifts)?;
        let hint = self.bad_swap().map(Hint::SwapBack);
        let hint = hint.or_else(|| self.game.hint()).ok_or(RunError::NoHint)?;
        self.lifts = left;
        Ok(hint)
    }

    /// The swapped domino to turn back, if the board has no answer as the
    /// dominoes now are: one that is enough by itself, or else the first.
    fn bad_swap(&self) -> Option<usize> {
        let answers = |dominoes: &[Domino]| {
            let board = self.game.board();
            !board.solve(dominoes, 1).is_empty()
        };
        if answers(self.game.dominoes()) {
            return None;
        }
        let enough = self.swapped.iter().find(|&(&index, &old)| {
            let mut dominoes = self.game.dominoes().to_vec();
            dominoes[index] = old;
            answers(&dominoes)
        });
        enough
            .map(|(&index, _)| index)
            .or_else(|| self.swapped.keys().next().copied())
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
        self.freed.remove(&index);
        if self.game.placement(index).is_some() {
            self.newest = Some(index);
        } else if self.newest == Some(index) {
            self.newest = None;
        }
        self.check_won();
        Ok(outcome)
    }

    fn check_won(&mut self) {
        if self.number == self.length && self.game.is_solved() {
            self.end = Some(RunEnd::Won);
        }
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
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RunEnd {
    GaveUp,
    OutOfLifts,
    /// The boss was solved.
    Won,
}

/// Why a run refused a move or its next board.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RunError {
    /// The run has ended.
    Over,
    /// The next board was asked for before this one was solved.
    NotSolved,
    /// The next board was asked for before a power was chosen.
    NotChosen,
    /// A hint costs a lift, and none is left.
    NoLifts,
    /// There is nothing to say about this board.
    NoHint,
    /// That power is not one of those on offer.
    NotOffered,
    NotHeld(Power),
    Power(PowerError),
    Move(MoveError),
}

impl fmt::Display for RunError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            RunError::Over => write!(f, "the run is over"),
            RunError::NotSolved => write!(f, "this board is not solved yet"),
            RunError::NotChosen => write!(f, "choose a power first"),
            RunError::NoLifts => write!(f, "a hint costs a lift, and none is left"),
            RunError::NoHint => write!(f, "there is no hint for this board"),
            RunError::NotOffered => write!(f, "that power is not on offer"),
            RunError::NotHeld(_) => write!(f, "you do not have that power"),
            RunError::Power(error) => error.fmt(f),
            RunError::Move(error) => error.fmt(f),
        }
    }
}

impl std::error::Error for RunError {}
