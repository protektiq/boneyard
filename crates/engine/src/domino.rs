//! Dominoes and where they sit.

use std::fmt;

use crate::Cell;

/// A domino with two halves, each 0 to 6.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Domino {
    first: u8,
    second: u8,
}

impl Domino {
    pub fn new(first: u8, second: u8) -> Result<Domino, DominoError> {
        match [first, second].into_iter().find(|&half| half > 6) {
            Some(half) => Err(DominoError(half)),
            None => Ok(Domino { first, second }),
        }
    }

    pub fn first(self) -> u8 {
        self.first
    }

    pub fn second(self) -> u8 {
        self.second
    }
}

/// A half outside 0 to 6.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DominoError(pub u8);

impl fmt::Display for DominoError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "a domino half must be 0 to 6, not {}", self.0)
    }
}

impl std::error::Error for DominoError {}

/// A domino covering two cells that share an edge.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Placement {
    domino: Domino,
    first: Cell,
    second: Cell,
}

impl Placement {
    /// Puts the domino's first half on `first` and its second half on `second`.
    pub fn new(domino: Domino, first: Cell, second: Cell) -> Result<Placement, PlacementError> {
        if !first.is_beside(second) {
            return Err(PlacementError { first, second });
        }
        Ok(Placement {
            domino,
            first,
            second,
        })
    }

    pub fn domino(self) -> Domino {
        self.domino
    }

    /// Each covered cell with the value on it.
    pub fn halves(self) -> [(Cell, u8); 2] {
        [
            (self.first, self.domino.first),
            (self.second, self.domino.second),
        ]
    }
}

/// Two cells that do not share an edge.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PlacementError {
    pub first: Cell,
    pub second: Cell,
}

impl fmt::Display for PlacementError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "a domino needs two cells that share an edge")
    }
}

impl std::error::Error for PlacementError {}
