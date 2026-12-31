//! Outlines drawn in text, for boards of a chosen shape.
//!
//! A `#` is a cell, and `.` or a space is not. Every outline that parses can be
//! covered by dominoes, which bipartite matching decides: on a checkerboard,
//! each domino covers one dark cell and one light one.

use std::fmt;

use crate::Cell;

/// A double-six set has 28 dominoes, each covering two cells.
const MOST_CELLS: usize = 56;

/// A set of cells that dominoes can cover, moved to the top and left.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Outline {
    /// In reading order.
    cells: Vec<Cell>,
}

impl Outline {
    pub fn parse(drawing: &str) -> Result<Outline, OutlineError> {
        // Where each cell was drawn, as line and column from 0.
        let mut drawn = Vec::new();
        for (line, text) in drawing.lines().enumerate() {
            for (column, mark) in text.chars().enumerate() {
                match mark {
                    '#' => drawn.push((line, column)),
                    '.' | ' ' => {}
                    _ => {
                        return Err(OutlineError::UnknownMark {
                            mark,
                            line: line + 1,
                            column: column + 1,
                        });
                    }
                }
            }
        }
        let cells = drawn.len();
        if cells == 0 {
            return Err(OutlineError::Empty);
        }
        if cells > MOST_CELLS {
            return Err(OutlineError::TooManyCells { cells });
        }
        if !cells.is_multiple_of(2) {
            return Err(OutlineError::Odd { cells });
        }

        let top = drawn.iter().map(|&(line, _)| line).min().unwrap_or(0);
        let left = drawn.iter().map(|&(_, column)| column).min().unwrap_or(0);
        let moved = drawn
            .iter()
            .map(|&(line, column)| {
                Some(Cell {
                    row: u8::try_from(line - top).ok()?,
                    col: u8::try_from(column - left).ok()?,
                })
            })
            .collect::<Option<Vec<Cell>>>()
            .ok_or(OutlineError::TooSpreadOut)?;
        let outline = Outline { cells: moved };

        let order: Vec<usize> = (0..cells).collect();
        let partners = matching(&order, &outline.neighbors());
        if let Some(uncovered) = partners.iter().position(Option::is_none) {
            let (line, column) = drawn[uncovered];
            return Err(OutlineError::NoTiling {
                cells,
                fit: partners.iter().flatten().count() / 2,
                line: line + 1,
                column: column + 1,
            });
        }
        Ok(outline)
    }

    /// The cells, in reading order.
    pub fn cells(&self) -> &[Cell] {
        &self.cells
    }

    /// The cells beside each cell, by their place in [`Outline::cells`].
    pub(crate) fn neighbors(&self) -> Vec<Vec<usize>> {
        self.cells
            .iter()
            .map(|cell| {
                (0..self.cells.len())
                    .filter(|&other| cell.is_beside(self.cells[other]))
                    .collect()
            })
            .collect()
    }
}

/// As many pairs of neighbors as fit without sharing a cell: each cell's
/// partner, if it has one. `order` and the order within `neighbors` decide
/// which of the largest matchings is found.
pub(crate) fn matching(order: &[usize], neighbors: &[Vec<usize>]) -> Vec<Option<usize>> {
    // Two-color the cells, so that paths can start from one color only.
    let mut dark: Vec<Option<bool>> = vec![None; neighbors.len()];
    for start in 0..neighbors.len() {
        if dark[start].is_some() {
            continue;
        }
        dark[start] = Some(true);
        let mut stack = vec![start];
        while let Some(here) = stack.pop() {
            for &there in &neighbors[here] {
                if dark[there].is_none() {
                    dark[there] = dark[here].map(|color| !color);
                    stack.push(there);
                }
            }
        }
    }

    let mut partners = vec![None; neighbors.len()];
    for &cell in order {
        if dark[cell] == Some(true) {
            let mut visited = vec![false; neighbors.len()];
            augment(cell, neighbors, &mut visited, &mut partners);
        }
    }
    partners
}

/// Finds `cell` a partner, moving other pairs along if that frees one.
fn augment(
    cell: usize,
    neighbors: &[Vec<usize>],
    visited: &mut [bool],
    partners: &mut [Option<usize>],
) -> bool {
    for &there in &neighbors[cell] {
        if visited[there] {
            continue;
        }
        visited[there] = true;
        if partners[there].is_none_or(|other| augment(other, neighbors, visited, partners)) {
            partners[there] = Some(cell);
            partners[cell] = Some(there);
            return true;
        }
    }
    false
}

/// Why a drawing is not an outline. Lines and columns count from 1.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OutlineError {
    Empty,
    UnknownMark {
        mark: char,
        line: usize,
        column: usize,
    },
    TooManyCells {
        cells: usize,
    },
    /// More than 256 rows or columns from one side to the other.
    TooSpreadOut,
    Odd {
        cells: usize,
    },
    /// At most `fit` dominoes go in, and the cell drawn at `line` and `column`
    /// is one they can leave bare.
    NoTiling {
        cells: usize,
        fit: usize,
        line: usize,
        column: usize,
    },
}

impl fmt::Display for OutlineError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match *self {
            OutlineError::Empty => write!(f, "the outline has no cells"),
            OutlineError::UnknownMark { mark, line, column } => write!(
                f,
                "line {line}, column {column} holds {mark:?}; use '#', '.', or a space"
            ),
            OutlineError::TooManyCells { cells } => write!(
                f,
                "the outline has {cells} cells, and a domino set covers at most {MOST_CELLS}"
            ),
            OutlineError::TooSpreadOut => {
                write!(f, "the outline is more than 256 rows or columns across")
            }
            OutlineError::Odd { cells } => write!(
                f,
                "the outline has {cells} cells, and dominoes cover an even number"
            ),
            OutlineError::NoTiling {
                cells,
                fit,
                line,
                column,
            } => write!(
                f,
                "dominoes cannot cover this outline: at most {fit} fit in its {cells} cells, \
                 which can leave line {line}, column {column} bare"
            ),
        }
    }
}

impl std::error::Error for OutlineError {}
