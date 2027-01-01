//! The board: cells split into regions, each with one rule or none.

use std::collections::BTreeSet;
use std::fmt;

use serde::{Deserialize, Serialize};

/// A square on the grid. Row 0 is the top and column 0 is the left.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Cell {
    pub row: u8,
    pub col: u8,
}

impl Cell {
    /// Whether the two cells share an edge.
    pub fn is_beside(self, other: Cell) -> bool {
        u16::from(self.row.abs_diff(other.row)) + u16::from(self.col.abs_diff(other.col)) == 1
    }
}

/// What the values in a region must satisfy.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "value", rename_all = "snake_case")]
pub enum Rule {
    /// The values add up to exactly this.
    Sum(u32),
    /// The values add up to more than this.
    GreaterThan(u32),
    /// The values add up to less than this.
    LessThan(u32),
    AllEqual,
    AllDifferent,
    /// The values add up to this, give or take one. No board is generated
    /// with it: it is an exact sum that a run's power has relaxed.
    Near(u32),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Region {
    pub cells: Vec<Cell>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rule: Option<Rule>,
}

/// A set of cells split into regions. Every board has at least one region,
/// no region is empty, and no cell appears twice.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Board {
    regions: Vec<Region>,
}

impl Board {
    pub fn new(regions: Vec<Region>) -> Result<Board, BoardError> {
        if regions.is_empty() {
            return Err(BoardError::NoRegions);
        }
        let mut seen = BTreeSet::new();
        for region in &regions {
            if region.cells.is_empty() {
                return Err(BoardError::EmptyRegion);
            }
            for &cell in &region.cells {
                if !seen.insert(cell) {
                    return Err(BoardError::RepeatedCell(cell));
                }
            }
        }
        Ok(Board { regions })
    }

    pub fn regions(&self) -> &[Region] {
        &self.regions
    }

    /// Changes the rule of a region that exists.
    pub(crate) fn set_rule(&mut self, region: usize, rule: Rule) {
        self.regions[region].rule = Some(rule);
    }

    pub fn contains(&self, cell: Cell) -> bool {
        self.regions
            .iter()
            .any(|region| region.cells.contains(&cell))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BoardError {
    NoRegions,
    EmptyRegion,
    RepeatedCell(Cell),
}

impl fmt::Display for BoardError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            BoardError::NoRegions => write!(f, "a board needs at least one region"),
            BoardError::EmptyRegion => write!(f, "a region has no cells"),
            BoardError::RepeatedCell(cell) => {
                write!(f, "row {}, column {} is listed twice", cell.row, cell.col)
            }
        }
    }
}

impl std::error::Error for BoardError {}
