//! Puzzles and games in progress as JSON, tagged with a format version.
//! Reading checks everything, so damaged text gives an error and never a game
//! that could not have been played.

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use crate::{
    Board, Cell, Difficulty, Direction, Domino, Fog, Game, History, JsonError, Placement, Puzzle,
    Region, RegionStatus,
};

/// The version written into every saved puzzle and game.
pub const SAVE_VERSION: u32 = 2;

/// The whole double-six set, and the cells it covers. No board is larger.
const MOST_DOMINOES: usize = 28;
const MOST_CELLS: usize = 2 * MOST_DOMINOES;

/// A game as it is kept between visits.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SavedGame {
    pub puzzle: Puzzle,
    pub history: History,
    /// Whether a move has been made, which is what starts the clock.
    pub started: bool,
    /// The time on the clock.
    pub elapsed_ms: u64,
}

impl SavedGame {
    /// A puzzle that nobody has touched.
    pub fn new(puzzle: Puzzle) -> SavedGame {
        let game = Game::new(puzzle.board.clone(), puzzle.dominoes.clone());
        SavedGame::untouched(puzzle, game)
    }

    /// [`SavedGame::new`] in the puzzle's fog. A puzzle that no fog is fair
    /// for, as a version 1 board can be, shows every rule.
    pub fn fogged(puzzle: Puzzle) -> SavedGame {
        let Some(fog) = puzzle.fog() else {
            return SavedGame::new(puzzle);
        };
        let game = Game::fogged(puzzle.board.clone(), puzzle.dominoes.clone(), &fog);
        SavedGame::untouched(puzzle, game)
    }

    pub(crate) fn untouched(puzzle: Puzzle, game: Game) -> SavedGame {
        SavedGame {
            puzzle,
            history: History::new(game),
            started: false,
            elapsed_ms: 0,
        }
    }

    pub fn to_json(&self) -> String {
        write(&GameData {
            version: SAVE_VERSION,
            puzzle: PuzzleData::from(&self.puzzle),
            past: self.history.past().iter().map(pieces).collect(),
            past_hidden: self.history.past().iter().map(hidden).collect(),
            pieces: pieces(self.history.game()),
            hidden: hidden(self.history.game()),
            started: self.started,
            elapsed_ms: self.elapsed_ms,
        })
    }

    pub fn from_json(text: &str) -> Result<SavedGame, JsonError> {
        let data: GameData = read(text, SAVE_VERSION)?;
        let puzzle = data.puzzle.puzzle()?;
        if data.past.len() != data.past_hidden.len() {
            return Err(JsonError::Damaged("the history is incomplete"));
        }
        let past = data
            .past
            .iter()
            .zip(&data.past_hidden)
            .map(|(pieces, hidden)| set_out(&puzzle.board, &puzzle.dominoes, pieces, hidden))
            .collect::<Result<Vec<_>, _>>()?;
        let game = set_out(&puzzle.board, &puzzle.dominoes, &data.pieces, &data.hidden)?;
        Ok(SavedGame {
            puzzle,
            history: History::resume(game, past),
            started: data.started,
            elapsed_ms: data.elapsed_ms,
        })
    }
}

impl Puzzle {
    pub fn to_json(&self) -> String {
        write(&PuzzleData::from(self))
    }

    pub fn from_json(text: &str) -> Result<Puzzle, JsonError> {
        read::<PuzzleData>(text, SAVE_VERSION)?.puzzle()
    }
}

/// Read first, so a newer format is reported by its number.
#[derive(Deserialize)]
struct Header {
    version: u32,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct GameData {
    version: u32,
    puzzle: PuzzleData,
    past: Vec<Vec<PieceData>>,
    /// The regions still fogged in each of those states.
    past_hidden: Vec<Vec<usize>>,
    pieces: Vec<PieceData>,
    /// The regions still fogged. Empty without fog.
    hidden: Vec<usize>,
    started: bool,
    elapsed_ms: u64,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct PuzzleData {
    version: u32,
    seed: u64,
    difficulty: Difficulty,
    generator_version: u32,
    regions: Vec<Region>,
    dominoes: Vec<[u8; 2]>,
    solution: Vec<PlacedData>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct PlacedData {
    halves: [u8; 2],
    cells: [Cell; 2],
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct PieceData {
    facing: Direction,
    at: Option<Cell>,
}

pub(crate) fn write(data: &impl Serialize) -> String {
    serde_json::to_string(data).expect("only numbers, lists, and names")
}

pub(crate) fn read<T: DeserializeOwned>(text: &str, version: u32) -> Result<T, JsonError> {
    // A JSON array would otherwise be read as the fields in order.
    if !text.trim_start().starts_with('{') {
        return Err(JsonError::Syntax("expected a JSON object".into()));
    }
    let syntax = |error: serde_json::Error| JsonError::Syntax(error.to_string());
    let header: Header = serde_json::from_str(text).map_err(syntax)?;
    if header.version != version {
        return Err(JsonError::Version(header.version));
    }
    serde_json::from_str(text).map_err(syntax)
}

impl From<&Puzzle> for PuzzleData {
    fn from(puzzle: &Puzzle) -> PuzzleData {
        PuzzleData {
            version: SAVE_VERSION,
            seed: puzzle.seed,
            difficulty: puzzle.difficulty,
            generator_version: puzzle.generator_version,
            regions: puzzle.board.regions().to_vec(),
            dominoes: puzzle
                .dominoes
                .iter()
                .map(|domino| [domino.first(), domino.second()])
                .collect(),
            solution: puzzle
                .solution
                .iter()
                .map(|placement| {
                    let [(a, x), (b, y)] = placement.halves();
                    PlacedData {
                        halves: [x, y],
                        cells: [a, b],
                    }
                })
                .collect(),
        }
    }
}

impl PuzzleData {
    pub(crate) fn puzzle(self) -> Result<Puzzle, JsonError> {
        let damaged = JsonError::Damaged;
        if self.version != SAVE_VERSION {
            return Err(JsonError::Version(self.version));
        }
        let cells = || self.regions.iter().flat_map(|region| &region.cells);
        if cells().count() > MOST_CELLS
            || cells().any(|cell| usize::from(cell.row.max(cell.col)) >= MOST_CELLS)
        {
            return Err(damaged("the board is too large"));
        }
        if self.dominoes.is_empty() || self.dominoes.len() > MOST_DOMINOES {
            return Err(damaged("the tray is the wrong size"));
        }
        let board = Board::new(self.regions).map_err(JsonError::Board)?;
        let domino = |[a, b]: [u8; 2]| Domino::new(a, b).map_err(|_| damaged("a bad domino"));
        let dominoes = self
            .dominoes
            .iter()
            .map(|&halves| domino(halves))
            .collect::<Result<Vec<_>, _>>()?;
        let solution = self
            .solution
            .iter()
            .map(|placed| {
                let [first, second] = placed.cells;
                Placement::new(domino(placed.halves)?, first, second)
                    .map_err(|_| damaged("a domino in two places"))
            })
            .collect::<Result<Vec<_>, _>>()?;

        // The solution must solve the board with exactly these dominoes.
        let kinds = |dominoes: &mut dyn Iterator<Item = Domino>| {
            let mut kinds: Vec<(u8, u8)> = dominoes
                .map(|d| (d.first().min(d.second()), d.first().max(d.second())))
                .collect();
            kinds.sort_unstable();
            kinds
        };
        let solves = board
            .check(&solution)
            .is_ok_and(|all| all.iter().all(|&status| status == RegionStatus::Met));
        let used = kinds(&mut solution.iter().map(|placement| placement.domino()));
        if !solves || used != kinds(&mut dominoes.iter().copied()) {
            return Err(damaged("the solution does not solve the board"));
        }
        Ok(Puzzle {
            seed: self.seed,
            difficulty: self.difficulty,
            generator_version: self.generator_version,
            board,
            dominoes,
            solution,
        })
    }
}

pub(crate) fn pieces(game: &Game) -> Vec<PieceData> {
    (0..game.dominoes().len())
        .filter_map(|index| {
            Some(PieceData {
                facing: game.facing(index)?,
                at: game.placement(index).map(|placed| placed.halves()[0].0),
            })
        })
        .collect()
}

pub(crate) fn hidden(game: &Game) -> Vec<usize> {
    (0..game.board().regions().len())
        .filter(|&region| !game.is_revealed(region))
        .collect()
}

/// A game as it was saved: the regions that were fogged, and where each
/// domino was.
pub(crate) fn set_out(
    board: &Board,
    dominoes: &[Domino],
    pieces: &[PieceData],
    hidden: &[usize],
) -> Result<Game, JsonError> {
    if pieces.len() != dominoes.len() {
        return Err(JsonError::Damaged("the tray is the wrong size"));
    }
    let regions = board.regions().len();
    if hidden.iter().any(|&region| region >= regions) {
        return Err(JsonError::Damaged("fog where there is no region"));
    }
    let lit = Fog::new((0..regions).filter(|region| !hidden.contains(region)));
    let mut game = Game::fogged(board.clone(), dominoes.to_vec(), &lit);
    for (index, piece) in pieces.iter().enumerate() {
        game.restore(index, piece.facing, piece.at)
            .map_err(|_| JsonError::Damaged("a domino where none could be"))?;
    }
    Ok(game)
}
