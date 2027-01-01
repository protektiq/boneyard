//! A board with its dominoes, and the moves a player can make.

use std::fmt;

use serde::{Deserialize, Serialize};

use crate::{Board, Cell, Domino, Fog, Placement, RegionStatus, Rule};

/// Which way a domino's second half lies from its first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Direction {
    Right,
    Down,
    Left,
    Up,
}

impl Direction {
    /// A quarter turn clockwise, with row 0 at the top.
    pub fn clockwise(self) -> Direction {
        match self {
            Direction::Right => Direction::Down,
            Direction::Down => Direction::Left,
            Direction::Left => Direction::Up,
            Direction::Up => Direction::Right,
        }
    }

    pub fn opposite(self) -> Direction {
        self.clockwise().clockwise()
    }

    /// The next cell this way, unless it would leave the grid's numbering.
    fn step(self, from: Cell) -> Option<Cell> {
        let Cell { row, col } = from;
        let (row, col) = match self {
            Direction::Right => (row, col.checked_add(1)?),
            Direction::Down => (row.checked_add(1)?, col),
            Direction::Left => (row, col.checked_sub(1)?),
            Direction::Up => (row.checked_sub(1)?, col),
        };
        Some(Cell { row, col })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Piece {
    facing: Direction,
    /// Where the first half is, or `None` in the tray.
    at: Option<Cell>,
}

/// A game in progress. Dominoes are named by their position in
/// [`Game::dominoes`]. Every placed domino is wholly on the board and no two
/// overlap: a move that would break this is refused and changes nothing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Game {
    board: Board,
    dominoes: Vec<Domino>,
    pieces: Vec<Piece>,
    /// Whether each region's rule shows. All true without fog.
    revealed: Vec<bool>,
}

impl Game {
    /// Starts with every domino in the tray, facing right.
    pub fn new(board: Board, dominoes: Vec<Domino>) -> Game {
        let tray = Piece {
            facing: Direction::Right,
            at: None,
        };
        let pieces = vec![tray; dominoes.len()];
        let revealed = vec![true; board.regions().len()];
        Game {
            board,
            dominoes,
            pieces,
            revealed,
        }
    }

    /// [`Game::new`] with every rule hidden but those the fog leaves lit. A
    /// domino reveals the rules of the regions it is in or beside.
    pub fn fogged(board: Board, dominoes: Vec<Domino>, fog: &Fog) -> Game {
        let mut game = Game::new(board, dominoes);
        for (region, revealed) in game.revealed.iter_mut().enumerate() {
            *revealed = fog.is_lit(region);
        }
        game
    }

    /// Whether a region's rule shows. False for a region that does not exist.
    pub fn is_revealed(&self, region: usize) -> bool {
        self.revealed.get(region) == Some(&true)
    }

    /// The rule a player may see: none if the region is still fogged.
    pub fn visible_rule(&self, region: usize) -> Option<Rule> {
        if !self.is_revealed(region) {
            return None;
        }
        self.board.regions()[region].rule
    }

    /// Shows a region's rule. The region must exist.
    pub(crate) fn reveal(&mut self, region: usize) {
        self.revealed[region] = true;
    }

    /// Changes the rule of a region that exists.
    pub(crate) fn set_rule(&mut self, region: usize, rule: Rule) {
        self.board.set_rule(region, rule);
    }

    /// Changes what is on a domino that exists. It stays where it is.
    pub(crate) fn set_domino(&mut self, index: usize, domino: Domino) {
        self.dominoes[index] = domino;
    }

    /// Keeps everything `later` has revealed, as undo must.
    pub(crate) fn keep_revealed(&mut self, later: &Game) {
        for (mine, &theirs) in self.revealed.iter_mut().zip(&later.revealed) {
            *mine |= theirs;
        }
    }

    pub fn board(&self) -> &Board {
        &self.board
    }

    pub fn dominoes(&self) -> &[Domino] {
        &self.dominoes
    }

    /// Which way a domino faces, on the board or in the tray.
    pub fn facing(&self, index: usize) -> Option<Direction> {
        self.pieces.get(index).map(|piece| piece.facing)
    }

    /// Where a domino sits, or `None` if it is in the tray or does not exist.
    pub fn placement(&self, index: usize) -> Option<Placement> {
        let piece = self.pieces.get(index)?;
        let first = piece.at?;
        let second = piece.facing.step(first)?;
        Placement::new(self.dominoes[index], first, second).ok()
    }

    /// Every domino on the board, ready for [`Board::check`].
    pub fn placements(&self) -> Vec<Placement> {
        (0..self.pieces.len())
            .filter_map(|index| self.placement(index))
            .collect()
    }

    /// The status of every region, in the order of [`Board::regions`].
    pub fn statuses(&self) -> Vec<RegionStatus> {
        // A game's placements are always legal, so the check cannot fail.
        self.board
            .check(&self.placements())
            .unwrap_or_else(|_| vec![RegionStatus::Open; self.board.regions().len()])
    }

    /// Whether every cell is covered and every rule holds.
    pub fn is_solved(&self) -> bool {
        self.statuses()
            .iter()
            .all(|&status| status == RegionStatus::Met)
    }

    /// Puts a domino's first half on `at`, keeping the way it faces. The domino
    /// may come from the tray or from elsewhere on the board.
    pub fn place(&mut self, index: usize, at: Cell) -> Result<(), MoveError> {
        let facing = self.piece(index)?.facing;
        self.put(index, at, facing)
    }

    /// Sends a domino back to the tray. It keeps the way it faces.
    pub fn remove(&mut self, index: usize) -> Result<(), MoveError> {
        if self.piece(index)?.at.is_none() {
            return Err(MoveError::InTray(index));
        }
        self.pieces[index].at = None;
        Ok(())
    }

    /// Turns a domino 90 degrees clockwise around its first half. If that does
    /// not fit, turns it around the second half. If that does not fit either,
    /// flips it end to end where it is. A domino in the tray just turns.
    pub fn rotate(&mut self, index: usize) -> Result<(), MoveError> {
        let Piece { facing, at } = self.piece(index)?;
        let turned = facing.clockwise();
        let Some(first) = at else {
            self.pieces[index].facing = turned;
            return Ok(());
        };
        let second = facing.step(first).ok_or(MoveError::OffBoard)?;
        if self.put(index, first, turned).is_ok() {
            return Ok(());
        }
        // The second half stays put, so the first half goes behind it.
        if let Some(pivoted) = turned.opposite().step(second)
            && self.put(index, pivoted, turned).is_ok()
        {
            return Ok(());
        }
        self.put(index, second, facing.opposite())
    }

    /// Puts a domino back as it was saved, on the board or in the tray.
    pub(crate) fn restore(
        &mut self,
        index: usize,
        facing: Direction,
        at: Option<Cell>,
    ) -> Result<(), MoveError> {
        self.piece(index)?;
        match at {
            Some(at) => self.put(index, at, facing),
            None => {
                self.pieces[index] = Piece { facing, at };
                Ok(())
            }
        }
    }

    fn piece(&self, index: usize) -> Result<Piece, MoveError> {
        self.pieces
            .get(index)
            .copied()
            .ok_or(MoveError::NoSuchDomino(index))
    }

    /// Sets an existing domino down, if both halves have a free cell.
    fn put(&mut self, index: usize, at: Cell, facing: Direction) -> Result<(), MoveError> {
        let second = facing.step(at).ok_or(MoveError::OffBoard)?;
        for cell in [at, second] {
            if !self.board.contains(cell) {
                return Err(MoveError::OffBoard);
            }
            let taken = (0..self.pieces.len())
                .filter(|&other| other != index)
                .filter_map(|other| self.placement(other))
                .any(|other| other.halves().iter().any(|&(used, _)| used == cell));
            if taken {
                return Err(MoveError::Overlap(cell));
            }
        }
        self.pieces[index] = Piece {
            facing,
            at: Some(at),
        };
        for (region, revealed) in self.board.regions().iter().zip(&mut self.revealed) {
            *revealed |= region.is_revealed_from(at) || region.is_revealed_from(second);
        }
        Ok(())
    }
}

/// Why a move was refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MoveError {
    NoSuchDomino(usize),
    /// The domino is in the tray, so it cannot be removed.
    InTray(usize),
    /// Part of the domino would not be on the board.
    OffBoard,
    /// Another domino is already on this cell.
    Overlap(Cell),
    /// The board is solved, so its dominoes stay where they are.
    Solved,
}

impl fmt::Display for MoveError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            MoveError::NoSuchDomino(index) => write!(f, "there is no domino {index}"),
            MoveError::InTray(index) => write!(f, "domino {index} is already in the tray"),
            MoveError::Solved => write!(f, "the board is already solved"),
            MoveError::OffBoard => write!(f, "the domino would not be on the board"),
            MoveError::Overlap(cell) => {
                write!(
                    f,
                    "row {}, column {} is already covered",
                    cell.row, cell.col
                )
            }
        }
    }
}

impl std::error::Error for MoveError {}
