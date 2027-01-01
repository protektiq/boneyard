//! The seeded generator: tile a random shape, or a drawn [`Outline`], with
//! dominoes, carve it into regions, then take each region's rule from the values in it. From version 2
//! it then tightens the rules until the deduction solver can finish the board
//! with the steps its difficulty allows, and draws again if the board cannot
//! be finished or turns out too easy.
//!
//! The same seed, difficulty, and version give the same puzzle on every
//! machine. Any change to what this file draws from the random stream, or in
//! what order, needs a new [`GENERATOR_VERSION`]. So does a change to what the
//! deduction solver can do.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use rand_chacha::ChaCha8Rng;
use rand_chacha::rand_core::{Rng, SeedableRng};
use serde::{Deserialize, Serialize};

use crate::shape::matching;
use crate::{Board, Cell, Domino, Fog, Outline, Placement, Region, Rule, Technique};

/// The version to store beside every seed.
pub const GENERATOR_VERSION: u32 = 2;

/// The first version that can fill a drawn outline.
const FIRST_SHAPED_VERSION: u32 = 2;

/// How many boards to draw inside an outline before giving up. A random shape
/// is retried until one works, but an outline may be too small to ever need the
/// steps a difficulty asks for.
const SHAPED_TRIES: u32 = 1_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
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

    /// The easiest and hardest that a board's hardest step may be.
    pub fn steps(self) -> (Technique, Technique) {
        match self {
            Difficulty::Easy => (Technique::OnlyFit, Technique::RegionLimit),
            Difficulty::Medium => (Technique::OnlySpot, Technique::TrayCount),
            Difficulty::Hard => (Technique::Contradiction, Technique::Contradiction),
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
    /// The arrangement the rules were taken from. From version 2, every
    /// solution has the same values.
    pub solution: Vec<Placement>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GenerateError {
    /// This engine cannot rebuild boards from that generator version.
    Version(u32),
    /// No board of that difficulty turned up inside the outline.
    NoBoard { tries: u32 },
}

impl fmt::Display for GenerateError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            GenerateError::Version(version) => write!(f, "unknown generator version {version}"),
            GenerateError::NoBoard { tries } => write!(
                f,
                "no board of this difficulty fit the outline in {tries} tries"
            ),
        }
    }
}

impl std::error::Error for GenerateError {}

/// Keeps the order rules are hidden in apart from the streams boards are drawn
/// from.
const FOG_STREAM: u64 = 16;

impl Puzzle {
    /// Fog for this puzzle, hiding rules one at a time for as long as the board
    /// stays fair. `None` if logic cannot finish it with every rule showing,
    /// which can happen to a version 1 board.
    pub fn fog(&self) -> Option<Fog> {
        let hardest = self.difficulty.steps().1;
        let fair = |lit: &BTreeSet<usize>| {
            let fog = Fog::new(lit.iter().copied());
            self.board.check_fog(&fog, &self.dominoes, hardest).is_ok()
        };
        let regions = self.board.regions();
        let mut order: Vec<usize> = (0..regions.len())
            .filter(|&region| regions[region].rule.is_some())
            .collect();
        let mut lit: BTreeSet<usize> = order.iter().copied().collect();
        if !fair(&lit) {
            return None;
        }
        let mut draw = Draw::new(self.seed, self.difficulty);
        draw.0.set_stream(FOG_STREAM + self.difficulty as u64);
        draw.shuffle(&mut order);
        for region in order {
            lit.remove(&region);
            if !fair(&lit) {
                lit.insert(region);
            }
        }
        Some(Fog::new(lit))
    }
}

/// Builds the puzzle for a seed. Version 1 boards can still be rebuilt, but
/// logic alone may not finish them.
pub fn generate(
    seed: u64,
    difficulty: Difficulty,
    generator_version: u32,
) -> Result<Puzzle, GenerateError> {
    if !(1..=GENERATOR_VERSION).contains(&generator_version) {
        return Err(GenerateError::Version(generator_version));
    }
    let mut draw = Draw::new(seed, difficulty);

    let (board, solution) = loop {
        let (values, solution, regions) = draw.board(difficulty, generator_version);
        if generator_version == 1 {
            break (board(regions), solution);
        }
        if let Some(board) = draw.tighten(difficulty, &values, &solution, regions) {
            break (board, solution);
        }
    };

    Ok(draw.puzzle(seed, difficulty, generator_version, board, solution))
}

/// Builds the puzzle for a seed inside an outline. The difficulty decides which
/// steps the board needs, and the outline decides its size.
pub fn generate_in(
    outline: &Outline,
    seed: u64,
    difficulty: Difficulty,
    generator_version: u32,
) -> Result<Puzzle, GenerateError> {
    if !(FIRST_SHAPED_VERSION..=GENERATOR_VERSION).contains(&generator_version) {
        return Err(GenerateError::Version(generator_version));
    }
    let mut draw = Draw::new(seed, difficulty);

    for _ in 0..SHAPED_TRIES {
        let pairs = draw.pairs(outline);
        let (values, solution, regions) = draw.fill(&pairs, generator_version);
        if let Some(board) = draw.tighten(difficulty, &values, &solution, regions) {
            return Ok(draw.puzzle(seed, difficulty, generator_version, board, solution));
        }
    }
    Err(GenerateError::NoBoard {
        tries: SHAPED_TRIES,
    })
}

fn board(regions: Vec<Region>) -> Board {
    Board::new(regions).expect("regions are non-empty and share no cell")
}

/// Reading order, so the board does not record how it was carved.
fn in_reading_order(regions: &mut [Region]) {
    for region in regions.iter_mut() {
        region.cells.sort_unstable();
    }
    regions.sort_unstable_by_key(|region| region.cells[0]);
}

fn sum_of(cells: &[Cell], values: &BTreeMap<Cell, u8>) -> Rule {
    Rule::Sum(cells.iter().map(|cell| u32::from(values[cell])).sum())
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

/// The values on a drawn shape, the dominoes that put them there, and the
/// regions carved over them.
type Drawn = (BTreeMap<Cell, u8>, Vec<Placement>, Vec<Region>);

/// The random choices. Every number is drawn as a `u32`, never a `usize`.
pub(crate) struct Draw(ChaCha8Rng);

impl Draw {
    fn new(seed: u64, difficulty: Difficulty) -> Draw {
        let mut rng = ChaCha8Rng::seed_from_u64(seed);
        // Each difficulty draws from its own stream, so one seed gives
        // unrelated boards.
        rng.set_stream(difficulty as u64);
        Draw(rng)
    }

    /// Draws from a stream of the caller's own.
    pub(crate) fn on_stream(seed: u64, stream: u64) -> Draw {
        let mut rng = ChaCha8Rng::seed_from_u64(seed);
        rng.set_stream(stream);
        Draw(rng)
    }

    /// Draws the order of the tray and puts the puzzle together.
    fn puzzle(
        &mut self,
        seed: u64,
        difficulty: Difficulty,
        generator_version: u32,
        board: Board,
        solution: Vec<Placement>,
    ) -> Puzzle {
        let mut dominoes: Vec<Domino> = solution
            .iter()
            .map(|placement| lower_first(placement.domino()))
            .collect();
        self.shuffle(&mut dominoes);
        Puzzle {
            seed,
            difficulty,
            generator_version,
            board,
            dominoes,
            solution,
        }
    }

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

    pub(crate) fn shuffle<T>(&mut self, items: &mut [T]) {
        for last in (1..items.len()).rev() {
            let other = self.below(last as u32 + 1) as usize;
            items.swap(last, other);
        }
    }

    /// A random shape, its dominoes, and regions whose rules they meet.
    fn board(&mut self, difficulty: Difficulty, version: u32) -> Drawn {
        let (count, rows, cols) = difficulty.size();
        let shape = loop {
            if let Some(shape) = self.shape(count, rows, cols) {
                break shape;
            }
        };
        self.fill(&trimmed(shape), version)
    }

    /// Dominoes on these pairs of cells, and regions whose rules they meet.
    fn fill(&mut self, shape: &[[Cell; 2]], version: u32) -> Drawn {
        let (values, solution) = self.tile(shape);
        // Tightening leaves few "all different" rules, so from version 2 two
        // cells are enough for one.
        let fewest_different = if version == 1 { 3 } else { 2 };
        let regions = self.regions(&values, fewest_different);
        (values, solution, regions)
    }

    /// One way, of many, to cover the outline with pairs of cells.
    fn pairs(&mut self, outline: &Outline) -> Vec<[Cell; 2]> {
        let cells = outline.cells();
        let mut neighbors = outline.neighbors();
        for beside in &mut neighbors {
            self.shuffle(beside);
        }
        let mut order: Vec<usize> = (0..cells.len()).collect();
        self.shuffle(&mut order);
        // An outline can be covered, so every cell has a partner.
        let mut pairs: Vec<[Cell; 2]> = matching(&order, &neighbors)
            .into_iter()
            .enumerate()
            .filter_map(|(one, two)| two.filter(|&two| one < two).map(|two| [one, two]))
            .map(|pair| pair.map(|at| cells[at]))
            .collect();
        self.shuffle(&mut pairs);
        pairs
    }

    /// Tightens rules until the deduction solver can finish the board. `None`
    /// if it cannot, or if it does so without the steps the difficulty needs.
    fn tighten(
        &mut self,
        difficulty: Difficulty,
        values: &BTreeMap<Cell, u8>,
        solution: &[Placement],
        mut regions: Vec<Region>,
    ) -> Option<Board> {
        let (needed, allowed) = difficulty.steps();
        let dominoes: Vec<Domino> = solution.iter().map(|p| p.domino()).collect();
        loop {
            let tried = board(regions.clone());
            let (deduction, unplaced) = tried.deduce_to_the_end(&dominoes, allowed);
            if deduction.solved {
                return (deduction.hardest() >= Some(needed)).then_some(tried);
            }
            if !self.tighten_one(values, &unplaced, &mut regions) {
                return None;
            }
        }
    }

    /// Turns one loose rule of an unfinished region into an exact sum.
    /// "All different" goes last, or hardly any would survive. `false` if
    /// there is none.
    fn tighten_one(
        &mut self,
        values: &BTreeMap<Cell, u8>,
        unplaced: &[Cell],
        regions: &mut [Region],
    ) -> bool {
        let mut loose: Vec<usize> = (0..regions.len())
            .filter(|&i| {
                !matches!(regions[i].rule, Some(Rule::Sum(_) | Rule::AllEqual))
                    && regions[i].cells.iter().any(|cell| unplaced.contains(cell))
            })
            .collect();
        if loose
            .iter()
            .any(|&i| regions[i].rule != Some(Rule::AllDifferent))
        {
            loose.retain(|&i| regions[i].rule != Some(Rule::AllDifferent));
        }
        if loose.is_empty() {
            return false;
        }
        let region = &mut regions[loose[self.below(loose.len() as u32) as usize]];
        region.rule = Some(sum_of(&region.cells, values));
        true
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
    fn regions(&mut self, values: &BTreeMap<Cell, u8>, fewest_different: usize) -> Vec<Region> {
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
            let rule = self.rule(&held, fewest_different);
            regions.push(Region { cells, rule });
        }

        in_reading_order(&mut regions);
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
    fn rule(&mut self, values: &[u8], fewest_different: usize) -> Option<Rule> {
        let size = values.len() as u32;
        let sum: u32 = values.iter().map(|&value| u32::from(value)).sum();
        let distinct = values.iter().collect::<BTreeSet<_>>().len() == values.len();
        let roll = self.below(100);
        if size == 1 && roll < 30 {
            None
        } else if values.len() >= fewest_different && distinct && roll < 50 {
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
