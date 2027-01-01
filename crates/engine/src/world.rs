//! World files: the boards of an adventure, each named by what builds it.
//!
//! A board is a seed, a difficulty, a generator version, and for a shaped board
//! an outline. The generator and the fog it chooses are the same on every
//! machine, so the file need not hold the board itself.

use std::collections::BTreeSet;
use std::fmt;

use serde::{Deserialize, Serialize};

use crate::{
    Deduction, Difficulty, Fog, GenerateError, JsonError, Outline, Puzzle, Technique, generate,
    generate_in,
};

/// The version every world file states.
pub const WORLD_VERSION: u32 = 1;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct World {
    pub name: String,
    /// In the order they are meant to be played.
    pub boards: Vec<WorldBoard>,
    pub boss: WorldBoard,
    /// Told once the boss is solved, a paragraph at a time.
    pub ending: Vec<String>,
    /// Announces what solving the boss earns.
    pub reward: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WorldBoard {
    /// Unique within its world, and what progress is saved under.
    pub id: String,
    pub difficulty: Difficulty,
    pub seed: u64,
    pub generator_version: u32,
    pub outline: Option<Outline>,
    /// The boards that lead here. Solving any one of them opens this board,
    /// and a board that none leads to is open from the start.
    pub after: Vec<String>,
    /// Told once this board is solved. Empty for no story.
    pub story: String,
}

/// The version written into saved progress.
const PROGRESS_VERSION: u32 = 1;

/// Which boards of a world have been solved.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Progress {
    solved: BTreeSet<String>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct ProgressData {
    version: u32,
    solved: BTreeSet<String>,
}

impl Progress {
    pub fn is_solved(&self, id: &str) -> bool {
        self.solved.contains(id)
    }

    /// Notes that a board has been solved. A board that is not open in this
    /// world is not noted. Returns whether anything changed.
    pub fn record(&mut self, world: &World, id: &str) -> bool {
        world.is_open(id, self) && self.solved.insert(id.to_string())
    }

    pub fn to_json(&self) -> String {
        let data = ProgressData {
            version: PROGRESS_VERSION,
            solved: self.solved.clone(),
        };
        serde_json::to_string(&data).expect("only numbers, lists, and names")
    }

    pub fn from_json(text: &str) -> Result<Progress, JsonError> {
        // A JSON array would otherwise be read as the fields in order.
        if !text.trim_start().starts_with('{') {
            return Err(JsonError::Syntax("expected a JSON object".into()));
        }
        let syntax = |error: serde_json::Error| JsonError::Syntax(error.to_string());
        let header: Header = serde_json::from_str(text).map_err(syntax)?;
        if header.version != PROGRESS_VERSION {
            return Err(JsonError::Version(header.version));
        }
        let data: ProgressData = serde_json::from_str(text).map_err(syntax)?;
        Ok(Progress {
            solved: data.solved,
        })
    }
}

/// A world's board, ready to play.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FogBoard {
    pub puzzle: Puzzle,
    pub fog: Fog,
    /// How logic finishes the board in its fog.
    pub deduction: Deduction,
}

/// How hard a fog board is. Ratings compare by the hardest step, then the
/// effort, then the size.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Rating {
    pub hardest: Technique,
    /// Every step of the deduction, harder kinds counting for more.
    pub effort: u32,
    pub dominoes: u32,
}

impl Technique {
    fn effort(self) -> u32 {
        match self {
            Technique::OnlyFit => 1,
            Technique::NoRoom | Technique::RegionLimit => 2,
            Technique::OnlySpot => 3,
            Technique::TrayCount => 4,
            Technique::Contradiction => 10,
        }
    }
}

impl FogBoard {
    /// The puzzle in the fog the engine chooses for it. `None` if no fog is
    /// fair, as can happen to a version 1 board.
    pub fn new(puzzle: Puzzle) -> Option<FogBoard> {
        let fog = puzzle.fog()?;
        let hardest = puzzle.difficulty.steps().1;
        let deduction = puzzle
            .board
            .check_fog(&fog, &puzzle.dominoes, hardest)
            .ok()?;
        Some(FogBoard {
            puzzle,
            fog,
            deduction,
        })
    }

    pub fn rating(&self) -> Rating {
        let steps = &self.deduction.steps;
        Rating {
            hardest: self.deduction.hardest().unwrap_or(Technique::OnlyFit),
            effort: steps.iter().map(|step| step.technique.effort()).sum(),
            dominoes: self.puzzle.dominoes.len() as u32,
        }
    }
}

impl WorldBoard {
    /// Generates the board and its fog. This runs the solver many times.
    pub fn build(&self) -> Result<FogBoard, WorldError> {
        let failed = |reason| WorldError::Board {
            id: self.id.clone(),
            reason,
        };
        let puzzle = match &self.outline {
            Some(outline) => {
                generate_in(outline, self.seed, self.difficulty, self.generator_version)
            }
            None => generate(self.seed, self.difficulty, self.generator_version),
        }
        .map_err(|error| failed(Some(error)))?;
        FogBoard::new(puzzle).ok_or_else(|| failed(None))
    }

    /// Whether a puzzle is this board's, as one read back from storage might
    /// not be once the world file has changed.
    pub fn made(&self, puzzle: &Puzzle) -> bool {
        let shaped = self.outline.as_ref().is_none_or(|outline| {
            let cells: BTreeSet<_> = (puzzle.board.regions().iter())
                .flat_map(|region| region.cells.iter().copied())
                .collect();
            cells == outline.cells().iter().copied().collect()
        });
        shaped
            && (puzzle.seed, puzzle.difficulty, puzzle.generator_version)
                == (self.seed, self.difficulty, self.generator_version)
    }
}

/// Read first, so a newer format is reported by its number.
#[derive(Deserialize)]
struct Header {
    version: u32,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct WorldData {
    #[serde(rename = "version")]
    _version: u32,
    name: String,
    boards: Vec<BoardData>,
    boss: BoardData,
    #[serde(default)]
    ending: Vec<String>,
    #[serde(default)]
    reward: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct BoardData {
    id: String,
    difficulty: Difficulty,
    seed: u64,
    generator_version: u32,
    /// One string for each row, as [`Outline::parse`] reads it.
    outline: Option<Vec<String>>,
    #[serde(default)]
    after: Vec<String>,
    #[serde(default)]
    story: String,
}

impl BoardData {
    fn board(self) -> Result<WorldBoard, WorldError> {
        let outline = match self.outline {
            Some(rows) => {
                Some(
                    Outline::parse(&rows.join("\n")).map_err(|error| WorldError::Outline {
                        id: self.id.clone(),
                        reason: error.to_string(),
                    })?,
                )
            }
            None => None,
        };
        Ok(WorldBoard {
            id: self.id,
            difficulty: self.difficulty,
            seed: self.seed,
            generator_version: self.generator_version,
            outline,
            after: self.after,
            story: self.story,
        })
    }
}

impl World {
    /// Reads a world file. Boards are built only when asked for.
    pub fn from_json(text: &str) -> Result<World, WorldError> {
        // A JSON array would otherwise be read as the fields in order.
        if !text.trim_start().starts_with('{') {
            return Err(WorldError::Syntax("a world must be a JSON object".into()));
        }
        let syntax = |error: serde_json::Error| WorldError::Syntax(error.to_string());
        let header: Header = serde_json::from_str(text).map_err(syntax)?;
        if header.version != WORLD_VERSION {
            return Err(WorldError::Version(header.version));
        }
        let data: WorldData = serde_json::from_str(text).map_err(syntax)?;
        let world = World {
            name: data.name,
            boards: data
                .boards
                .into_iter()
                .map(BoardData::board)
                .collect::<Result<_, _>>()?,
            boss: data.boss.board()?,
            ending: data.ending,
            reward: data.reward,
        };
        let mut ids = BTreeSet::new();
        if let Some(repeated) = world.all().find(|board| !ids.insert(&board.id)) {
            return Err(WorldError::RepeatedId(repeated.id.clone()));
        }
        // Paths lead only forwards, so every board can be reached.
        let mut earlier = BTreeSet::new();
        for board in world.all() {
            if !board.after.iter().all(|id| earlier.contains(id)) {
                return Err(WorldError::Path {
                    id: board.id.clone(),
                });
            }
            earlier.insert(&board.id);
        }
        Ok(world)
    }

    /// The boards and then the boss.
    pub fn all(&self) -> impl Iterator<Item = &WorldBoard> {
        self.boards.iter().chain([&self.boss])
    }

    pub fn board(&self, id: &str) -> Option<&WorldBoard> {
        self.all().find(|board| board.id == id)
    }

    /// Whether the world's reward has been earned, which takes the boss.
    pub fn reward_earned(&self, progress: &Progress) -> bool {
        progress.is_solved(&self.boss.id)
    }

    /// Whether a board may be played: it has been solved, no path leads to it,
    /// or a board that leads to it has been solved.
    pub fn is_open(&self, id: &str, progress: &Progress) -> bool {
        self.board(id).is_some_and(|board| {
            progress.is_solved(id)
                || board.after.is_empty()
                || board.after.iter().any(|from| progress.is_solved(from))
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WorldError {
    /// The text is not JSON in the expected shape.
    Syntax(String),
    /// The file was written in a format this engine does not read.
    Version(u32),
    RepeatedId(String),
    /// A path to this board starts at no earlier board.
    Path {
        id: String,
    },
    Outline {
        id: String,
        reason: String,
    },
    /// The generator gave no board, or with no reason, no fog was fair.
    Board {
        id: String,
        reason: Option<GenerateError>,
    },
}

impl fmt::Display for WorldError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            WorldError::Syntax(message) => write!(f, "unreadable world: {message}"),
            WorldError::Version(version) => write!(f, "unknown world version {version}"),
            WorldError::RepeatedId(id) => write!(f, "two boards are called {id}"),
            WorldError::Path { id } => {
                write!(f, "board {id}: a path must come from an earlier board")
            }
            WorldError::Outline { id, reason } => write!(f, "board {id}: {reason}"),
            WorldError::Board {
                id,
                reason: Some(reason),
            } => write!(f, "board {id}: {reason}"),
            WorldError::Board { id, reason: None } => {
                write!(f, "board {id}: no fog is fair for it")
            }
        }
    }
}

impl std::error::Error for WorldError {}
