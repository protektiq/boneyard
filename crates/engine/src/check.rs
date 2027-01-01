//! Reports whether each region is open, met, or broken.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use crate::{Board, Cell, Placement, Rule};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RegionStatus {
    /// Some cell is still empty.
    Open,
    /// Every cell is covered and the rule holds, or there is no rule.
    Met,
    /// Every cell is covered and the rule does not hold.
    Broken,
}

impl Board {
    /// The status of every region, in the order of [`Board::regions`].
    pub fn check(&self, placements: &[Placement]) -> Result<Vec<RegionStatus>, CheckError> {
        let cells: BTreeSet<Cell> = self
            .regions()
            .iter()
            .flat_map(|region| region.cells.iter().copied())
            .collect();
        let mut values = BTreeMap::new();
        for placement in placements {
            for (cell, value) in placement.halves() {
                if !cells.contains(&cell) {
                    return Err(CheckError::OffBoard(cell));
                }
                if values.insert(cell, value).is_some() {
                    return Err(CheckError::Overlap(cell));
                }
            }
        }
        Ok(self
            .regions()
            .iter()
            .map(|region| {
                let covered: Option<Vec<u8>> = region
                    .cells
                    .iter()
                    .map(|cell| values.get(cell).copied())
                    .collect();
                match covered {
                    None => RegionStatus::Open,
                    Some(values) if region.rule.is_none_or(|rule| holds(rule, &values)) => {
                        RegionStatus::Met
                    }
                    Some(_) => RegionStatus::Broken,
                }
            })
            .collect())
    }
}

/// Whether a full region's values satisfy its rule.
fn holds(rule: Rule, values: &[u8]) -> bool {
    let sum = || values.iter().map(|&value| u32::from(value)).sum::<u32>();
    match rule {
        Rule::Sum(target) => sum() == target,
        Rule::GreaterThan(target) => sum() > target,
        Rule::LessThan(target) => sum() < target,
        Rule::AllEqual => values.windows(2).all(|pair| pair[0] == pair[1]),
        Rule::AllDifferent => values.iter().collect::<BTreeSet<_>>().len() == values.len(),
        Rule::Near(target) => sum().abs_diff(target) <= 1,
    }
}

/// Placements that cannot all be on the board at once.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CheckError {
    OffBoard(Cell),
    Overlap(Cell),
}

impl fmt::Display for CheckError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (cell, problem) = match self {
            CheckError::OffBoard(cell) => (cell, "is not on the board"),
            CheckError::Overlap(cell) => (cell, "is covered twice"),
        };
        write!(f, "row {}, column {} {problem}", cell.row, cell.col)
    }
}

impl std::error::Error for CheckError {}
