//! The seeded generator: tile a random shape with dominoes, carve it into
//! regions, then take each region's rule from the values in it.
//!
//! The same seed, difficulty, and version give the same puzzle on every
//! machine. Any change to what this file draws from the random stream, or in
//! what order, needs a new [`GENERATOR_VERSION`].

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use rand_chacha::ChaCha8Rng;
use rand_chacha::rand_core::{Rng, SeedableRng};

use crate::{Board, Cell, Domino, Placement, Region, Rule};

/// The version to store beside every seed.
pub const GENERATOR_VERSION: u32 = 1;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Difficulty {
    Easy,
    Medium,
    Hard,
}

impl Difficulty {
    /// How many dominoes, and the most rows and columns the shape may fill.
    fn size(self) -> (u32, u8, u8) {
        match self {
            Difficulty::Easy => (5, 4, 4),
            Difficulty::Medium => (8, 5, 5),
            Difficulty::Hard => (14, 6, 7),
        }
    }
}

/// A generated board, its tray, and one way to solve it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Puzzle {
    pub seed: u64,
    pub difficulty: Difficulty,
    pub generator_version: u32,
    pub board: Board,
    /// Lower half first, in an order that says nothing about the solution.
    pub dominoes: Vec<Domino>,
    /// The arrangement the rules were taken from. Others may also solve it.
    pub solution: Vec<Placement>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GenerateError {
    /// This engine cannot rebuild boards from that generator version.
    Version(u32),
}

impl fmt::Display for GenerateError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            GenerateError::Version(version) => write!(f, "unknown generator version {version}"),
        }
    }
}

impl std::error::Error for GenerateError {}

/// Builds the puzzle for a seed.
pub fn generate(
    seed: u64,
    difficulty: Difficulty,
    generator_version: u32,
) -> Result<Puzzle, GenerateError> {
    if generator_version != GENERATOR_VERSION {
        return Err(GenerateError::Version(generator_version));
    }
    let mut rng = ChaCha8Rng::seed_from_u64(seed);
    // Each difficulty draws from its own stream, so one seed gives unrelated
    // boards.
    rng.set_stream(difficulty as u64);
    let mut draw = Draw(rng);

    let (count, rows, cols) = difficulty.size();
    let shape = loop {
        if let Some(shape) = draw.shape(count, rows, cols) {
            break shape;
        }
    };
    let (values, solution) = draw.tile(&trimmed(shape));
    let regions = draw.regions(&values);

    let mut dominoes: Vec<Domino> = solution
        .iter()
        .map(|placement| lower_first(placement.domino()))
        .collect();
    draw.shuffle(&mut dominoes);

    Ok(Puzzle {
        seed,
        difficulty,
        generator_version,
        board: Board::new(regions).expect("regions are non-empty and share no cell"),
        dominoes,
        solution,
    })
}

fn lower_first(domino: Domino) -> Domino {
    let (a, b) = (domino.first(), domino.second());
    Domino::new(a.min(b), a.max(b)).expect("both halves came from a domino")
}

/// Moves a shape against the top and left edges.
fn trimmed(shape: Vec<[Cell; 2]>) -> Vec<[Cell; 2]> {
    let cells = || shape.iter().flatten();
    let top = cells().map(|cell| cell.row).min().unwrap_or(0);
    let left = cells().map(|cell| cell.col).min().unwrap_or(0);
    shape
        .iter()
        .map(|pair| {
            pair.map(|cell| Cell {
                row: cell.row - top,
                col: cell.col - left,
            })
        })
        .collect()
}

/// The random choices. Every number is drawn as a `u32`, never a `usize`.
struct Draw(ChaCha8Rng);

impl Draw {
    /// A number from 0 up to but not including `limit`, each equally likely.
    fn below(&mut self, limit: u32) -> u32 {
        // Draws past the last whole multiple of `limit` would favor low ones.
        let zone = u32::MAX - u32::MAX % limit;
        loop {
            let drawn = self.0.next_u32();
            if drawn < zone {
                return drawn % limit;
            }
        }
    }

    fn chance(&mut self, percent: u32) -> bool {
        self.below(100) < percent
    }

    fn shuffle<T>(&mut self, items: &mut [T]) {
        for last in (1..items.len()).rev() {
            let other = self.below(last as u32 + 1) as usize;
            items.swap(last, other);
        }
    }

    /// A connected shape made of `count` domino-sized pairs of cells, or
    /// `None` if it boxed itself in.
    fn shape(&mut self, count: u32, rows: u8, cols: u8) -> Option<Vec<[Cell; 2]>> {
        let mut pairs = Vec::new();
        let mut used = BTreeSet::new();
        for _ in 0..count {
            let mut spots = Vec::new();
            for row in 0..rows {
                for col in 0..cols {
                    let here = Cell { row, col };
                    // Right and down reach every pair once.
                    let right = Cell { row, col: col + 1 };
                    let down = Cell { row: row + 1, col };
                    for there in [right, down] {
                        let pair = [here, there];
                        if there.row >= rows
                            || there.col >= cols
                            || pair.iter().any(|cell| used.contains(cell))
                        {
                            continue;
                        }
                        let touches = used.is_empty()
                            || used
                                .iter()
                                .any(|&cell| pair.iter().any(|half| half.is_beside(cell)));
                        if touches {
                            spots.push(pair);
                        }
                    }
                }
            }
            if spots.is_empty() {
                return None;
            }
            let pair = spots[self.below(spots.len() as u32) as usize];
            used.extend(pair);
            pairs.push(pair);
        }
        Some(pairs)
    }

    /// Lays a different domino from the double-six set on each pair of cells.
    fn tile(&mut self, shape: &[[Cell; 2]]) -> (BTreeMap<Cell, u8>, Vec<Placement>) {
        let mut set: Vec<(u8, u8)> = (0..7).flat_map(|a| (a..7).map(move |b| (a, b))).collect();
        self.shuffle(&mut set);
        let mut values = BTreeMap::new();
        let mut solution = Vec::new();
        for &[one, two] in shape {
            let matches = |cell: Cell, value: u8| {
                values
                    .iter()
                    .filter(|&(&other, &laid)| cell.is_beside(other) && laid == value)
                    .count()
            };
            // Of a few dominoes, take the one that best matches its neighbors,
            // so "all equal" regions can appear.
            let (mut best, mut best_score) = ((0, false), None);
            for (index, &(a, b)) in set.iter().take(6).enumerate() {
                for flipped in [false, true] {
                    let (x, y) = if flipped { (b, a) } else { (a, b) };
                    let score = matches(one, x) + matches(two, y);
                    if best_score.is_none_or(|top| score > top) {
                        (best, best_score) = ((index, flipped), Some(score));
                    }
                }
            }
            let (index, flipped) = best;
            let (a, b) = set.remove(index);
            // With nothing to match, either way round, so the lower half is not
            // always first.
            let flipped = if a != b && best_score == Some(0) {
                self.chance(50)
            } else {
                flipped
            };
            let (x, y) = if flipped { (b, a) } else { (a, b) };
            values.insert(one, x);
            values.insert(two, y);
            let domino = Domino::new(x, y).expect("the set holds halves 0 to 6");
            solution.push(Placement::new(domino, one, two).expect("a pair shares an edge"));
        }
        (values, solution)
    }

    /// Splits the cells into connected regions, each with a rule its values
    /// already meet.
    fn regions(&mut self, values: &BTreeMap<Cell, u8>) -> Vec<Region> {
        let mut order: Vec<Cell> = values.keys().copied().collect();
        self.shuffle(&mut order);
        let mut taken = BTreeSet::new();
        let mut regions = Vec::new();

        // First, some regions of matching values.
        for &start in &order {
            if taken.contains(&start) || !self.chance(40) {
                continue;
            }
            let cells = self.grow(start, 5, values, &taken, |value| value == values[&start]);
            if cells.len() > 1 {
                taken.extend(cells.iter().copied());
                regions.push(Region {
                    cells,
                    rule: Some(Rule::AllEqual),
                });
            }
        }

        // Then small regions over the rest.
        for &start in &order {
            if taken.contains(&start) {
                continue;
            }
            let max = 1 + self.below(3) as usize;
            let cells = self.grow(start, max, values, &taken, |_| true);
            taken.extend(cells.iter().copied());
            let held: Vec<u8> = cells.iter().map(|cell| values[cell]).collect();
            let rule = self.rule(&held);
            regions.push(Region { cells, rule });
        }

        // Reading order, so the board does not record how it was carved.
        for region in &mut regions {
            region.cells.sort_unstable();
        }
        regions.sort_unstable_by_key(|region| region.cells[0]);
        regions
    }

    /// A connected set of up to `max` free cells whose values `allows`.
    fn grow(
        &mut self,
        start: Cell,
        max: usize,
        values: &BTreeMap<Cell, u8>,
        taken: &BTreeSet<Cell>,
        allows: impl Fn(u8) -> bool,
    ) -> Vec<Cell> {
        let mut cells = vec![start];
        let mut next = 0;
        while next < cells.len() {
            let here = cells[next];
            let mut beside: Vec<(Cell, u8)> = values
                .iter()
                .map(|(&cell, &value)| (cell, value))
                .filter(|&(cell, _)| here.is_beside(cell))
                .collect();
            self.shuffle(&mut beside);
            for (cell, value) in beside {
                if cells.len() < max
                    && !taken.contains(&cell)
                    && !cells.contains(&cell)
                    && allows(value)
                {
                    cells.push(cell);
                }
            }
            next += 1;
        }
        cells
    }

    /// A rule that these values meet, or none for some single cells.
    fn rule(&mut self, values: &[u8]) -> Option<Rule> {
        let size = values.len() as u32;
        let sum: u32 = values.iter().map(|&value| u32::from(value)).sum();
        let distinct = values.iter().collect::<BTreeSet<_>>().len() == values.len();
        let roll = self.below(100);
        if size == 1 && roll < 30 {
            None
        } else if size > 2 && distinct && roll < 50 {
            Some(Rule::AllDifferent)
        } else if roll >= 80 && sum > 1 {
            Some(Rule::GreaterThan(sum - 1))
        } else if roll >= 62 && sum < size * 6 {
            Some(Rule::LessThan(sum + 1))
        } else {
            Some(Rule::Sum(sum))
        }
    }
}
