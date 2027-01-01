//! The exact solver: backtracking that counts distinct value grids.

use std::collections::{BTreeMap, BTreeSet};

use crate::{Board, Cell, Domino, Placement, Rule};

/// The value on every cell of a solved board.
pub type ValueGrid = BTreeMap<Cell, u8>;

impl Board {
    /// The distinct value grids that solve this board with these dominoes,
    /// stopping once `limit` have been found. Dominoes may be left over.
    ///
    /// Arrangements that differ only in where the dominoes lie share a value
    /// grid and count once.
    pub fn solve(&self, dominoes: &[Domino], limit: usize) -> Vec<ValueGrid> {
        let mut search = Search::new(self, dominoes, limit);
        let count = search.cells.len();
        if limit > 0 && count.is_multiple_of(2) && dominoes.len() >= count / 2 {
            search.step(count);
        }
        search.found
    }

    /// [`Board::solve`] with `placed` already down. Each must be one of the
    /// dominoes, on two free cells of this board, as a [`crate::Game`] keeps
    /// them.
    pub fn solve_from(
        &self,
        dominoes: &[Domino],
        placed: &[Placement],
        limit: usize,
    ) -> Vec<ValueGrid> {
        let mut search = Search::new(self, dominoes, limit);
        let count = search.cells.len();
        if limit == 0 || !count.is_multiple_of(2) || dominoes.len() < count / 2 {
            return search.found;
        }
        let mut empty = count;
        for placement in placed {
            if !search.set_down(placement) {
                return search.found;
            }
            empty -= 2;
        }
        search.step(empty);
        search.found
    }
}

struct Area {
    rule: Option<Rule>,
    empty: u32,
    sum: u32,
    /// How many cells show each value.
    shown: [u32; 7],
}

impl Area {
    /// The least and most the empty cells could still add, given how many
    /// halves of each value are left in the tray. `None` if the rule can no
    /// longer hold.
    fn range(&self, spare: &[u32; 7]) -> Option<(u32, u32)> {
        let reach = |values: &mut dyn Iterator<Item = u8>| {
            let mut left = self.empty;
            let mut total = 0;
            for value in values {
                let used = left.min(spare[usize::from(value)]);
                total += used * u32::from(value);
                left -= used;
            }
            (left == 0).then_some(total)
        };
        let mut low = reach(&mut (0..7))?;
        let mut high = reach(&mut (0..7).rev())?;
        match self.rule {
            None => {}
            Some(Rule::Sum(target)) => {
                let need = target.checked_sub(self.sum)?;
                low = low.max(need);
                high = high.min(need);
            }
            Some(Rule::Near(target)) => {
                low = low.max(target.saturating_sub(1).saturating_sub(self.sum));
                high = high.min(target.saturating_add(1).checked_sub(self.sum)?);
            }
            Some(Rule::GreaterThan(target)) => {
                low = low.max(target.saturating_add(1).saturating_sub(self.sum));
            }
            Some(Rule::LessThan(target)) => {
                high = high.min(target.checked_sub(self.sum + 1)?);
            }
            Some(Rule::AllEqual) => {
                let mut present = (0..7).filter(|&value| self.shown[value] > 0);
                match (present.next(), present.next()) {
                    (None, _) if spare.iter().any(|&count| count >= self.empty) => {}
                    (Some(value), None) if spare[value] >= self.empty => {
                        low = self.empty * value as u32;
                        high = low;
                    }
                    _ => return None,
                }
            }
            Some(Rule::AllDifferent) => {
                let fresh = (0..7)
                    .filter(|&value| self.shown[value] == 0 && spare[value] > 0)
                    .count();
                if fresh < self.empty as usize || self.shown.iter().any(|&count| count > 1) {
                    return None;
                }
            }
        }
        (low <= high).then_some((low, high))
    }
}

/// Cells are numbered in row order.
struct Search {
    cells: Vec<Cell>,
    neighbors: Vec<Vec<usize>>,
    area_of: Vec<usize>,
    areas: Vec<Area>,
    values: Vec<Option<u8>>,
    /// Dominoes left, counted by `[lower half][higher half]`.
    tray: [[u32; 7]; 7],
    /// Halves left, counted by value.
    spare: [u32; 7],
    seen: BTreeSet<Vec<u8>>,
    found: Vec<ValueGrid>,
    limit: usize,
}

impl Search {
    fn new(board: &Board, dominoes: &[Domino], limit: usize) -> Search {
        let mut areas = Vec::new();
        let mut owner = BTreeMap::new();
        for region in board.regions() {
            for &cell in &region.cells {
                owner.insert(cell, areas.len());
            }
            areas.push(Area {
                rule: region.rule,
                empty: region.cells.len() as u32,
                sum: 0,
                shown: [0; 7],
            });
        }
        let cells: Vec<Cell> = owner.keys().copied().collect();
        let neighbors = cells
            .iter()
            .map(|cell| {
                (0..cells.len())
                    .filter(|&other| cell.is_beside(cells[other]))
                    .collect()
            })
            .collect();
        let mut tray = [[0; 7]; 7];
        let mut spare = [0; 7];
        for domino in dominoes {
            let (a, b) = (domino.first(), domino.second());
            tray[usize::from(a.min(b))][usize::from(a.max(b))] += 1;
            spare[usize::from(a)] += 1;
            spare[usize::from(b)] += 1;
        }
        Search {
            values: vec![None; cells.len()],
            area_of: owner.values().copied().collect(),
            cells,
            neighbors,
            areas,
            tray,
            spare,
            seen: BTreeSet::new(),
            found: Vec::new(),
            limit,
        }
    }

    /// The empty cell with the fewest empty neighbors. Ties go to the region
    /// with the fewest empty cells, then the earliest cell.
    fn tightest(&self) -> Option<usize> {
        (0..self.cells.len())
            .filter(|&cell| self.values[cell].is_none())
            .min_by_key(|&cell| {
                let open = self.neighbors[cell]
                    .iter()
                    .filter(|&&other| self.values[other].is_none())
                    .count();
                (open, self.areas[self.area_of[cell]].empty)
            })
    }

    /// Whether every rule can still hold. This checks every region, not just
    /// the ones last covered, because a domino takes values others may need.
    fn can_finish(&self, empty: usize) -> bool {
        let (mut low, mut high) = (0, 0);
        for area in &self.areas {
            let Some((least, most)) = area.range(&self.spare) else {
                return false;
            };
            low += least;
            high += most;
        }
        // With no dominoes to spare, the empty cells take every value left, so
        // the regions together must be able to absorb exactly that total.
        if self.spare.iter().sum::<u32>() as usize != empty {
            return true;
        }
        let left: u32 = (0..7).zip(self.spare).map(|(value, n)| value * n).sum();
        (low..=high).contains(&left)
    }

    fn step(&mut self, empty: usize) {
        if empty == 0 {
            self.record();
            return;
        }
        if !self.can_finish(empty) {
            return;
        }
        let Some(a) = self.tightest() else { return };
        for next in 0..self.neighbors[a].len() {
            let b = self.neighbors[a][next];
            if self.values[b].is_some() {
                continue;
            }
            for low in 0..7u8 {
                for high in low..7 {
                    let (i, j) = (usize::from(low), usize::from(high));
                    if self.tray[i][j] == 0 {
                        continue;
                    }
                    self.tray[i][j] -= 1;
                    self.spare[i] -= 1;
                    self.spare[j] -= 1;
                    self.lay(a, low, b, high, empty);
                    if low != high {
                        self.lay(a, high, b, low, empty);
                    }
                    self.tray[i][j] += 1;
                    self.spare[i] += 1;
                    self.spare[j] += 1;
                    if self.found.len() >= self.limit {
                        return;
                    }
                }
            }
        }
    }

    /// Puts a domino down for good. False if the tray does not hold it or a
    /// cell is not free.
    fn set_down(&mut self, placement: &Placement) -> bool {
        let (x, y) = (placement.domino().first(), placement.domino().second());
        let (low, high) = (usize::from(x.min(y)), usize::from(x.max(y)));
        if self.tray[low][high] == 0 {
            return false;
        }
        let halves = placement.halves();
        let free = halves.map(|(cell, value)| {
            let found = self.cells.binary_search(&cell).ok();
            found
                .filter(|&at| self.values[at].is_none())
                .map(|at| (at, value))
        });
        let [Some((a, x)), Some((b, y))] = free else {
            return false;
        };
        self.tray[low][high] -= 1;
        self.spare[low] -= 1;
        self.spare[high] -= 1;
        self.cover(a, x);
        self.cover(b, y);
        true
    }

    /// Tries one domino one way round, then lifts it again.
    fn lay(&mut self, a: usize, x: u8, b: usize, y: u8, empty: usize) {
        if self.found.len() >= self.limit {
            return;
        }
        self.cover(a, x);
        self.cover(b, y);
        self.step(empty - 2);
        self.uncover(a, x);
        self.uncover(b, y);
    }

    fn cover(&mut self, cell: usize, value: u8) {
        self.values[cell] = Some(value);
        let area = &mut self.areas[self.area_of[cell]];
        area.empty -= 1;
        area.sum += u32::from(value);
        area.shown[usize::from(value)] += 1;
    }

    fn uncover(&mut self, cell: usize, value: u8) {
        self.values[cell] = None;
        let area = &mut self.areas[self.area_of[cell]];
        area.empty += 1;
        area.sum -= u32::from(value);
        area.shown[usize::from(value)] -= 1;
    }

    fn record(&mut self) {
        // A full region has a range only if its rule holds.
        if self
            .areas
            .iter()
            .any(|area| area.range(&self.spare).is_none())
        {
            return;
        }
        let key: Vec<u8> = self.values.iter().flatten().copied().collect();
        if self.seen.insert(key.clone()) {
            self.found
                .push(self.cells.iter().copied().zip(key).collect());
        }
    }
}
