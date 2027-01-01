//! Fog: a region's rule stays hidden until a domino covers a cell in that
//! region or beside it. Once revealed, it stays revealed.
//!
//! A fog board is fair if some rule shows at the start and the deduction solver
//! can finish it, reading each rule only once it has been revealed.

use std::collections::BTreeSet;
use std::fmt;

use crate::{Board, Cell, Deduction, Domino, Region, Technique};

/// The regions that show their rule before any domino is down, as indexes into
/// [`Board::regions`]. Every other region starts fogged.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Fog {
    lit: BTreeSet<usize>,
}

impl Fog {
    pub fn new(lit: impl IntoIterator<Item = usize>) -> Fog {
        Fog {
            lit: lit.into_iter().collect(),
        }
    }

    /// The regions that start revealed, in order.
    pub fn lit(&self) -> impl Iterator<Item = usize> + '_ {
        self.lit.iter().copied()
    }

    pub fn is_lit(&self, region: usize) -> bool {
        self.lit.contains(&region)
    }
}

impl Region {
    /// Whether a domino covering `cell` reveals this region's rule.
    pub(crate) fn is_revealed_from(&self, cell: Cell) -> bool {
        self.cells
            .iter()
            .any(|&own| own == cell || own.is_beside(cell))
    }
}

impl Board {
    /// The deduction, if the fog board is fair: a rule shows at the start, and
    /// logic finishes the board without a guess.
    pub fn check_fog(
        &self,
        fog: &Fog,
        dominoes: &[Domino],
        hardest: Technique,
    ) -> Result<Deduction, FogError> {
        let regions = self.regions();
        if let Some(region) = fog.lit().find(|&region| region >= regions.len()) {
            return Err(FogError::NoSuchRegion(region));
        }
        if !fog.lit().any(|region| regions[region].rule.is_some()) {
            return Err(FogError::NothingVisible);
        }
        let deduction = self.deduce_in_fog(fog, dominoes, hardest);
        if !deduction.solved {
            return Err(FogError::NeedsGuess);
        }
        Ok(deduction)
    }
}

/// Why a fog board is not fair.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FogError {
    NoSuchRegion(usize),
    /// No rule shows at the start.
    NothingVisible,
    /// Logic cannot finish the board from the rules it gets to see.
    NeedsGuess,
}

impl fmt::Display for FogError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            FogError::NoSuchRegion(region) => write!(f, "there is no region {region}"),
            FogError::NothingVisible => write!(f, "no rule shows at the start"),
            FogError::NeedsGuess => write!(f, "the board cannot be finished without a guess"),
        }
    }
}

impl std::error::Error for FogError {}
