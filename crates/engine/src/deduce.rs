//! The deduction solver: it uses only steps a person can explain, and records
//! them in order.
//!
//! Every step removes something that no solution has, so a board it finishes
//! has exactly one value grid. The generator accepts boards by what this file
//! can do, so a change to which steps it finds, or in what order, needs a new
//! [`crate::GENERATOR_VERSION`].

use crate::{Board, Cell, Domino, Fog, Placement, Rule};

/// The kinds of step, easiest first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Technique {
    /// A cell has only one neighbor to share a domino with, or only one domino
    /// that fits.
    OnlyFit,
    /// A domino here would cut off an odd number of cells.
    NoRoom,
    /// A region's rule cannot be met with that value, whatever the tray holds.
    RegionLimit,
    /// A domino has only one possible position.
    OnlySpot,
    /// The halves left in the tray cannot complete the region.
    TrayCount,
    /// Supposing it leads to a dead end.
    Contradiction,
}

/// What a step establishes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Conclusion {
    /// This domino goes here.
    Place(Placement),
    /// The cell holds none of these values. Bit `n` stands for value `n`.
    RuleOut { cell: Cell, values: u8 },
    /// No domino covers both cells.
    Separate(Cell, Cell),
    /// This domino covers these two cells, one way round or the other.
    Together(Domino, Cell, Cell),
    /// This domino does not go here this way round.
    Not(Placement),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Step {
    pub technique: Technique,
    /// The region the step reads its rule from, as an index into
    /// [`Board::regions`].
    pub region: Option<usize>,
    pub conclusion: Conclusion,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Deduction {
    pub steps: Vec<Step>,
    /// Whether the steps place a domino on every cell and meet every rule.
    pub solved: bool,
}

impl Deduction {
    /// The hardest kind of step used.
    pub fn hardest(&self) -> Option<Technique> {
        self.steps.iter().map(|step| step.technique).max()
    }
}

impl Board {
    /// Solves as far as logic goes, using no step harder than `hardest`. At
    /// most one step is a [`Technique::Contradiction`].
    pub fn deduce(&self, dominoes: &[Domino], hardest: Technique) -> Deduction {
        self.deduce_to_the_end(dominoes, hardest).0
    }

    /// [`Board::deduce`] on a fog board. A rule is read only once it shows:
    /// from the start, or after a step has said that a certain domino lies in
    /// the region or beside it. Supposing a placement reveals nothing.
    pub fn deduce_in_fog(&self, fog: &Fog, dominoes: &[Domino], hardest: Technique) -> Deduction {
        self.run(dominoes, hardest, Some(fog)).0
    }

    /// The steps from a board with `placed` down to the next one that says
    /// where a domino goes, reading only the `visible` rules, leaving out any
    /// that the last one does not rest on. It ends early if logic stalls. The placements must be ones some solution has.
    pub(crate) fn deduce_from(
        &self,
        dominoes: &[Domino],
        placed: &[Placement],
        visible: &[bool],
    ) -> Vec<Step> {
        let layout = Layout::new(self);
        let mut state = State::new(&layout, dominoes);
        state.visible = visible.to_vec();
        for &placement in placed {
            state.apply(&layout, Conclusion::Place(placement));
        }
        let start = state.clone();
        let mut steps = Vec::new();
        while !state.broken(&layout) && !state.finished() {
            let step = state
                .next_step(&layout, Technique::TrayCount)
                .or_else(|| state.contradiction(&layout));
            let Some(step) = step else { break };
            steps.push(step);
            if matches!(
                step.conclusion,
                Conclusion::Place(_) | Conclusion::Together(..)
            ) {
                break;
            }
            state.apply(&layout, step.conclusion);
        }
        // Latest first, drop each step that the rest still follow without.
        for drop in (0..steps.len().saturating_sub(1)).rev() {
            let mut fewer = steps.clone();
            fewer.remove(drop);
            if start.replays(&layout, &fewer) {
                steps = fewer;
            }
        }
        steps
    }

    /// [`Board::deduce`], with the cells it could not place a domino on.
    pub(crate) fn deduce_to_the_end(
        &self,
        dominoes: &[Domino],
        hardest: Technique,
    ) -> (Deduction, Vec<Cell>) {
        self.run(dominoes, hardest, None)
    }

    fn run(
        &self,
        dominoes: &[Domino],
        hardest: Technique,
        fog: Option<&Fog>,
    ) -> (Deduction, Vec<Cell>) {
        let layout = Layout::new(self);
        let mut state = State::new(&layout, dominoes);
        if let Some(fog) = fog {
            for (region, visible) in state.visible.iter_mut().enumerate() {
                *visible = fog.is_lit(region);
            }
        }
        let mut steps = Vec::new();
        let mut supposed = false;
        while !state.broken(&layout) && !state.finished() {
            let step = state.next_step(&layout, hardest).or_else(|| {
                if hardest < Technique::Contradiction || supposed {
                    return None;
                }
                supposed = true;
                state.contradiction(&layout)
            });
            let Some(step) = step else { break };
            state.apply(&layout, step.conclusion);
            state.reveal(&layout, step.conclusion);
            steps.push(step);
        }
        let solved = state.finished() && !state.broken(&layout);
        let unplaced = layout
            .cells
            .iter()
            .zip(&state.values)
            .filter_map(|(&cell, value)| value.is_none().then_some(cell))
            .collect();
        (Deduction { steps, solved }, unplaced)
    }
}

/// Which ordered pairs of values, as bits `7 * first + second`.
type Pairs = u64;

fn pair(x: u8, y: u8) -> Pairs {
    1 << (7 * x + y)
}

/// Every pair with this value on the first cell.
fn first_is(x: u8) -> Pairs {
    0x7f << (7 * x)
}

/// Every pair with this value on the second cell.
fn second_is(y: u8) -> Pairs {
    (0..7).fold(0, |all, x| all | pair(x, y))
}

fn pairs_in(mut pairs: Pairs) -> impl Iterator<Item = (u8, u8)> {
    std::iter::from_fn(move || {
        (pairs != 0).then(|| {
            let bit = pairs.trailing_zeros() as u8;
            pairs &= pairs - 1;
            (bit / 7, bit % 7)
        })
    })
}

/// The parts of a board that never change while solving. Cells are numbered in
/// row order.
struct Layout {
    cells: Vec<Cell>,
    /// Each pair of cells that share an edge, lower number first.
    edges: Vec<(usize, usize)>,
    edges_at: Vec<Vec<usize>>,
    areas: Vec<(Option<Rule>, Vec<usize>)>,
    /// The regions a domino on each cell would reveal.
    reveals: Vec<Vec<usize>>,
}

impl Layout {
    fn new(board: &Board) -> Layout {
        let mut cells: Vec<Cell> = board
            .regions()
            .iter()
            .flat_map(|region| region.cells.iter().copied())
            .collect();
        cells.sort_unstable();
        let number = |cell: &Cell| cells.binary_search(cell).expect("a cell of this board");
        let areas = board
            .regions()
            .iter()
            .map(|region| (region.rule, region.cells.iter().map(number).collect()))
            .collect();
        let mut edges = Vec::new();
        let mut edges_at = vec![Vec::new(); cells.len()];
        for a in 0..cells.len() {
            for b in a + 1..cells.len() {
                if cells[a].is_beside(cells[b]) {
                    edges_at[a].push(edges.len());
                    edges_at[b].push(edges.len());
                    edges.push((a, b));
                }
            }
        }
        let reveals = cells
            .iter()
            .map(|&cell| {
                (0..board.regions().len())
                    .filter(|&region| board.regions()[region].is_revealed_from(cell))
                    .collect()
            })
            .collect();
        Layout {
            cells,
            edges,
            edges_at,
            areas,
            reveals,
        }
    }
}

#[derive(Clone)]
struct State {
    /// What could still lie on each edge.
    open: Vec<Pairs>,
    /// The value on each cell a domino has been placed on.
    values: Vec<Option<u8>>,
    /// Dominoes left, counted by `[lower half][higher half]`.
    tray: [[u32; 7]; 7],
    /// Whether every domino in the tray must be used.
    exact: bool,
    /// Set when there are too few dominoes to cover the board.
    short: bool,
    /// Whether each region's rule can be read. All true without fog.
    visible: Vec<bool>,
}

impl State {
    fn new(layout: &Layout, dominoes: &[Domino]) -> State {
        let mut tray = [[0; 7]; 7];
        let mut all = 0;
        for domino in dominoes {
            let (a, b) = (domino.first(), domino.second());
            tray[usize::from(a.min(b))][usize::from(a.max(b))] += 1;
            all |= pair(a, b) | pair(b, a);
        }
        State {
            open: vec![all; layout.edges.len()],
            values: vec![None; layout.cells.len()],
            tray,
            exact: dominoes.len() * 2 == layout.cells.len(),
            short: dominoes.len() * 2 < layout.cells.len(),
            visible: vec![true; layout.areas.len()],
        }
    }

    fn finished(&self) -> bool {
        self.values.iter().all(Option::is_some)
    }

    /// The values the cell could still hold, as bits.
    fn domain(&self, layout: &Layout, cell: usize) -> u8 {
        if let Some(value) = self.values[cell] {
            return 1 << value;
        }
        let mut domain = 0;
        for &edge in &layout.edges_at[cell] {
            let first = layout.edges[edge].0 == cell;
            for (x, y) in pairs_in(self.open[edge]) {
                domain |= 1 << if first { x } else { y };
            }
        }
        domain
    }

    /// Halves left in the tray, counted by value.
    fn spare(&self) -> [u32; 7] {
        let mut spare = [0; 7];
        for (low, row) in self.tray.iter().enumerate() {
            for (high, &count) in row.iter().enumerate() {
                spare[low] += count;
                spare[high] += count;
            }
        }
        spare
    }

    /// Whether no solution can follow from here.
    fn broken(&self, layout: &Layout) -> bool {
        if self.short {
            return true;
        }
        let domains: Vec<u8> = (0..layout.cells.len())
            .map(|cell| self.domain(layout, cell))
            .collect();
        if domains.contains(&0) {
            return true;
        }
        let spare = self.spare();
        if layout
            .areas
            .iter()
            .zip(&self.visible)
            .any(|(area, &visible)| visible && !self.supports(area, &domains, None, Some(spare)))
        {
            return true;
        }
        self.exact
            && self.dominoes_left().any(|(low, high)| {
                let either = pair(low, high) | pair(high, low);
                self.open.iter().all(|&pairs| pairs & either == 0)
            })
    }

    fn dominoes_left(&self) -> impl Iterator<Item = (u8, u8)> + '_ {
        (0..7u8)
            .flat_map(|low| (low..7).map(move |high| (low, high)))
            .filter(|&(low, high)| self.tray[usize::from(low)][usize::from(high)] > 0)
    }

    /// Whether the region's rule can be met with `fixed` as one of its cells'
    /// values, taking the other values from each cell's domain. With `spare`,
    /// the empty cells also share the halves left in the tray.
    fn supports(
        &self,
        (rule, cells): &(Option<Rule>, Vec<usize>),
        domains: &[u8],
        fixed: Option<(usize, u8)>,
        mut spare: Option<[u32; 7]>,
    ) -> bool {
        let Some(rule) = *rule else { return true };
        let mut chosen = Tally::default();
        let mut free = Vec::new();
        for &cell in cells {
            match (self.values[cell], fixed) {
                (Some(value), _) => chosen.add(value),
                (None, Some((at, value))) if at == cell => {
                    if let Some(spare) = &mut spare {
                        let Some(left) = spare[usize::from(value)].checked_sub(1) else {
                            return false;
                        };
                        spare[usize::from(value)] = left;
                    }
                    chosen.add(value);
                }
                _ => free.push(domains[cell]),
            }
        }
        chosen.completes(rule, &free, &mut spare)
    }

    /// The easiest step that changes something, if there is one.
    fn next_step(&self, layout: &Layout, hardest: Technique) -> Option<Step> {
        type Finder = fn(&State, &Layout) -> Option<Step>;
        let finders: [(Technique, Finder); 5] = [
            (Technique::OnlyFit, State::only_fit),
            (Technique::NoRoom, State::no_room),
            (Technique::RegionLimit, |state, layout| {
                state.limit(layout, Technique::RegionLimit)
            }),
            (Technique::OnlySpot, State::only_spot),
            (Technique::TrayCount, |state, layout| {
                state.limit(layout, Technique::TrayCount)
            }),
        ];
        finders
            .into_iter()
            .take_while(|&(technique, _)| technique <= hardest)
            .find_map(|(_, find)| find(self, layout))
    }

    fn placement(&self, layout: &Layout, edge: usize, x: u8, y: u8) -> Placement {
        let (a, b) = layout.edges[edge];
        let domino = Domino::new(x, y).expect("values are 0 to 6");
        Placement::new(domino, layout.cells[a], layout.cells[b]).expect("an edge is shared")
    }

    fn only_fit(&self, layout: &Layout) -> Option<Step> {
        let step = |conclusion| Step {
            technique: Technique::OnlyFit,
            region: None,
            conclusion,
        };
        for cell in 0..layout.cells.len() {
            if self.values[cell].is_some() {
                continue;
            }
            let mut live = layout.edges_at[cell]
                .iter()
                .copied()
                .filter(|&edge| self.open[edge] != 0);
            let (Some(edge), None) = (live.next(), live.next()) else {
                continue;
            };
            if self.open[edge].count_ones() == 1 {
                let (x, y) = pairs_in(self.open[edge]).next()?;
                return Some(step(Conclusion::Place(self.placement(layout, edge, x, y))));
            }
            // The neighbor is spoken for, so its other edges are not.
            let (a, b) = layout.edges[edge];
            let partner = if a == cell { b } else { a };
            for &other in &layout.edges_at[partner] {
                if other != edge && self.open[other] != 0 {
                    let (a, b) = layout.edges[other];
                    return Some(step(Conclusion::Separate(layout.cells[a], layout.cells[b])));
                }
            }
        }
        None
    }

    fn no_room(&self, layout: &Layout) -> Option<Step> {
        for (edge, &(a, b)) in layout.edges.iter().enumerate() {
            if self.open[edge] != 0 && self.strands(layout, a, b) {
                return Some(Step {
                    technique: Technique::NoRoom,
                    region: None,
                    conclusion: Conclusion::Separate(layout.cells[a], layout.cells[b]),
                });
            }
        }
        None
    }

    /// Whether covering `a` and `b` leaves a group of empty cells that dominoes
    /// cannot fill, because it has an odd number of cells.
    fn strands(&self, layout: &Layout, a: usize, b: usize) -> bool {
        let mut seen: Vec<bool> = self.values.iter().map(Option::is_some).collect();
        seen[a] = true;
        seen[b] = true;
        let mut stack = Vec::new();
        for start in 0..layout.cells.len() {
            if seen[start] {
                continue;
            }
            seen[start] = true;
            stack.push(start);
            let mut size = 0u32;
            while let Some(here) = stack.pop() {
                size += 1;
                for &edge in &layout.edges_at[here] {
                    if self.open[edge] == 0 {
                        continue;
                    }
                    let (p, q) = layout.edges[edge];
                    let there = if p == here { q } else { p };
                    if !seen[there] {
                        seen[there] = true;
                        stack.push(there);
                    }
                }
            }
            if size % 2 == 1 {
                return true;
            }
        }
        false
    }

    /// A value that a cell's region cannot use.
    fn limit(&self, layout: &Layout, technique: Technique) -> Option<Step> {
        let domains: Vec<u8> = (0..layout.cells.len())
            .map(|cell| self.domain(layout, cell))
            .collect();
        let spare = (technique == Technique::TrayCount).then(|| self.spare());
        for (region, area) in layout.areas.iter().enumerate() {
            if !self.visible[region] {
                continue;
            }
            for &cell in &area.1 {
                if self.values[cell].is_some() {
                    continue;
                }
                let values = (0..7u8)
                    .filter(|&value| domains[cell] & (1 << value) != 0)
                    .filter(|&value| !self.supports(area, &domains, Some((cell, value)), spare))
                    .fold(0, |all, value| all | (1 << value));
                if values != 0 {
                    return Some(Step {
                        technique,
                        region: Some(region),
                        conclusion: Conclusion::RuleOut {
                            cell: layout.cells[cell],
                            values,
                        },
                    });
                }
            }
        }
        None
    }

    fn only_spot(&self, layout: &Layout) -> Option<Step> {
        if !self.exact {
            return None;
        }
        let step = |conclusion| {
            Some(Step {
                technique: Technique::OnlySpot,
                region: None,
                conclusion,
            })
        };
        for (low, high) in self.dominoes_left() {
            if self.tray[usize::from(low)][usize::from(high)] != 1 {
                continue;
            }
            let either = pair(low, high) | pair(high, low);
            let mut spots = (0..self.open.len()).filter(|&edge| self.open[edge] & either != 0);
            let (Some(edge), None) = (spots.next(), spots.next()) else {
                continue;
            };
            let here = self.open[edge] & either;
            if here.count_ones() == 1 {
                let (x, y) = pairs_in(here).next()?;
                return step(Conclusion::Place(self.placement(layout, edge, x, y)));
            }
            // Which way round is unknown, but both cells are spoken for.
            let (a, b) = layout.edges[edge];
            let crowded = self.open[edge] != here
                || [a, b].iter().any(|&cell| {
                    layout.edges_at[cell]
                        .iter()
                        .any(|&other| other != edge && self.open[other] != 0)
                });
            if crowded {
                let domino = Domino::new(low, high).expect("values are 0 to 6");
                return step(Conclusion::Together(
                    domino,
                    layout.cells[a],
                    layout.cells[b],
                ));
            }
        }
        None
    }

    /// Whether each step still follows when taken in order from here.
    fn replays(&self, layout: &Layout, steps: &[Step]) -> bool {
        let mut state = self.clone();
        steps.iter().all(|&step| {
            let follows = state.follows(layout, step);
            if follows {
                state.apply(layout, step.conclusion);
            }
            follows
        })
    }

    /// Whether the step's technique still reaches its conclusion from here.
    fn follows(&self, layout: &Layout, step: Step) -> bool {
        let number = |cell: Cell| layout.cells.binary_search(&cell).ok();
        let edge_of = |a: Cell, b: Cell| {
            let (a, b) = (number(a)?, number(b)?);
            let ends = (a.min(b), a.max(b));
            layout.edges.iter().position(|&edge| edge == ends)
        };
        let live = |cell: usize| -> Vec<usize> {
            let edges = layout.edges_at[cell].iter().copied();
            edges.filter(|&edge| self.open[edge] != 0).collect()
        };
        match (step.technique, step.conclusion) {
            (technique, Conclusion::Place(placement)) => {
                let [(a, x), (b, y)] = placement.halves();
                let (Some(edge), Some(at)) = (edge_of(a, b), number(a)) else {
                    return false;
                };
                let here = if layout.edges[edge].0 == at {
                    pair(x, y)
                } else {
                    pair(y, x)
                };
                if technique == Technique::OnlyFit {
                    let (a, b) = layout.edges[edge];
                    self.open[edge] == here && [a, b].iter().any(|&cell| live(cell) == [edge])
                } else {
                    let either = pair(x, y) | pair(y, x);
                    self.only_edge(x, y) == Some(edge) && self.open[edge] & either == here
                }
            }
            (Technique::OnlyFit, Conclusion::Separate(a, b)) => {
                let (Some(cut), Some(a), Some(b)) = (edge_of(a, b), number(a), number(b)) else {
                    return false;
                };
                // One end is the only partner of some other cell.
                [a, b].iter().any(|&partner| {
                    layout.edges_at[partner].iter().any(|&edge| {
                        let (p, q) = layout.edges[edge];
                        let cell = if p == partner { q } else { p };
                        edge != cut && self.values[cell].is_none() && live(cell) == [edge]
                    })
                })
            }
            (_, Conclusion::Separate(a, b)) => {
                let (Some(a), Some(b)) = (number(a), number(b)) else {
                    return false;
                };
                self.strands(layout, a, b)
            }
            (technique, Conclusion::RuleOut { cell, values }) => {
                let (Some(cell), Some(region)) = (number(cell), step.region) else {
                    return false;
                };
                let domains: Vec<u8> = (0..layout.cells.len())
                    .map(|cell| self.domain(layout, cell))
                    .collect();
                let spare = (technique == Technique::TrayCount).then(|| self.spare());
                let area = &layout.areas[region];
                (0..7u8)
                    .filter(|&value| values & domains[cell] & (1 << value) != 0)
                    .all(|value| !self.supports(area, &domains, Some((cell, value)), spare))
            }
            (_, Conclusion::Together(domino, a, b)) => {
                let only = self.only_edge(domino.first(), domino.second());
                only.is_some() && only == edge_of(a, b)
            }
            (_, Conclusion::Not(placement)) => self.dead_end(layout, placement),
        }
    }

    /// The one edge this domino, the only one of its kind left, can go on.
    fn only_edge(&self, x: u8, y: u8) -> Option<usize> {
        if !self.exact || self.tray[usize::from(x.min(y))][usize::from(x.max(y))] != 1 {
            return None;
        }
        let either = pair(x, y) | pair(y, x);
        let mut spots = (0..self.open.len()).filter(|&edge| self.open[edge] & either != 0);
        match (spots.next(), spots.next()) {
            (Some(edge), None) => Some(edge),
            _ => None,
        }
    }

    /// Whether easier steps show that no solution has this placement.
    fn dead_end(&self, layout: &Layout, placement: Placement) -> bool {
        let mut supposed = self.clone();
        supposed.apply(layout, Conclusion::Place(placement));
        loop {
            if supposed.broken(layout) {
                return true;
            }
            let Some(step) = supposed.next_step(layout, Technique::TrayCount) else {
                return false;
            };
            supposed.apply(layout, step.conclusion);
        }
    }

    /// Supposes each placement in turn, and reports the first that easier steps
    /// show to be impossible.
    fn contradiction(&self, layout: &Layout) -> Option<Step> {
        for edge in 0..self.open.len() {
            for (x, y) in pairs_in(self.open[edge]) {
                let placement = self.placement(layout, edge, x, y);
                if self.dead_end(layout, placement) {
                    return Some(Step {
                        technique: Technique::Contradiction,
                        region: None,
                        conclusion: Conclusion::Not(placement),
                    });
                }
            }
        }
        None
    }

    /// Shows the rules around a domino that a step has put down for certain,
    /// either way round.
    fn reveal(&mut self, layout: &Layout, conclusion: Conclusion) {
        let cells = match conclusion {
            Conclusion::Place(placement) => placement.halves().map(|(cell, _)| cell),
            Conclusion::Together(_, first, second) => [first, second],
            _ => return,
        };
        for cell in cells {
            if let Ok(cell) = layout.cells.binary_search(&cell) {
                for &region in &layout.reveals[cell] {
                    self.visible[region] = true;
                }
            }
        }
    }

    fn apply(&mut self, layout: &Layout, conclusion: Conclusion) {
        let number = |cell: Cell| {
            layout
                .cells
                .binary_search(&cell)
                .expect("a cell of this board")
        };
        let edge_of = |first: Cell, second: Cell| {
            let (a, b) = (number(first), number(second));
            let ends = (a.min(b), a.max(b));
            let edge = layout.edges.iter().position(|&edge| edge == ends);
            (edge.expect("cells that share an edge"), a > b)
        };
        match conclusion {
            Conclusion::Place(placement) => {
                let [(first, x), (second, y)] = placement.halves();
                for (cell, value) in [(number(first), x), (number(second), y)] {
                    self.values[cell] = Some(value);
                    for &edge in &layout.edges_at[cell] {
                        self.open[edge] = 0;
                    }
                }
                let count = &mut self.tray[usize::from(x.min(y))][usize::from(x.max(y))];
                *count -= 1;
                if *count == 0 {
                    for pairs in &mut self.open {
                        *pairs &= !(pair(x, y) | pair(y, x));
                    }
                }
            }
            Conclusion::RuleOut { cell, values } => {
                let cell = number(cell);
                for &edge in &layout.edges_at[cell] {
                    let first = layout.edges[edge].0 == cell;
                    for value in (0..7u8).filter(|&value| values & (1 << value) != 0) {
                        self.open[edge] &= !if first {
                            first_is(value)
                        } else {
                            second_is(value)
                        };
                    }
                }
            }
            Conclusion::Separate(first, second) => {
                let (edge, _) = edge_of(first, second);
                self.open[edge] = 0;
            }
            Conclusion::Together(domino, first, second) => {
                let (edge, _) = edge_of(first, second);
                let (x, y) = (domino.first(), domino.second());
                for cell in [number(first), number(second)] {
                    for &other in &layout.edges_at[cell] {
                        if other != edge {
                            self.open[other] = 0;
                        }
                    }
                }
                self.open[edge] &= pair(x, y) | pair(y, x);
            }
            Conclusion::Not(placement) => {
                let [(first, x), (second, y)] = placement.halves();
                let (edge, turned) = edge_of(first, second);
                self.open[edge] &= !if turned { pair(y, x) } else { pair(x, y) };
            }
        }
    }
}

/// The values chosen so far for one region.
#[derive(Clone, Copy, Default)]
struct Tally {
    count: u32,
    sum: u32,
    seen: u8,
    repeated: bool,
}

impl Tally {
    fn add(&mut self, value: u8) {
        self.repeated |= self.seen & (1 << value) != 0;
        self.seen |= 1 << value;
        self.sum += u32::from(value);
        self.count += 1;
    }

    /// Whether the rule can still hold, ignoring the cells not yet chosen.
    fn allows(&self, rule: Rule) -> bool {
        match rule {
            Rule::Sum(target) => self.sum <= target,
            Rule::LessThan(target) => self.sum < target,
            Rule::GreaterThan(_) => true,
            Rule::AllEqual => self.seen.count_ones() <= 1,
            Rule::AllDifferent => !self.repeated,
            Rule::Near(target) => self.sum <= target.saturating_add(1),
        }
    }

    /// Whether some choice for the `free` cells meets the rule.
    fn completes(&self, rule: Rule, free: &[u8], spare: &mut Option<[u32; 7]>) -> bool {
        if !self.allows(rule) {
            return false;
        }
        let Some((&domain, rest)) = free.split_first() else {
            return match rule {
                Rule::Sum(target) => self.sum == target,
                Rule::GreaterThan(target) => self.sum > target,
                Rule::Near(target) => self.sum.abs_diff(target) <= 1,
                _ => true,
            };
        };
        for value in 0..7u8 {
            let at = usize::from(value);
            if domain & (1 << value) == 0 || spare.is_some_and(|spare| spare[at] == 0) {
                continue;
            }
            if let Some(spare) = spare {
                spare[at] -= 1;
            }
            let mut next = *self;
            next.add(value);
            let found = next.completes(rule, rest, spare);
            if let Some(spare) = spare {
                spare[at] += 1;
            }
            if found {
                return true;
            }
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Difficulty, GENERATOR_VERSION, generate};

    /// The check used to shorten a hint agrees with the steps as they are
    /// found, whatever their kind.
    #[test]
    fn every_step_follows_from_where_it_was_found() {
        for difficulty in [Difficulty::Easy, Difficulty::Medium, Difficulty::Hard] {
            for seed in 0..60 {
                let puzzle = generate(seed, difficulty, GENERATOR_VERSION).expect("a board");
                let (_, hardest) = difficulty.steps();
                let deduction = puzzle.board.deduce(&puzzle.dominoes, hardest);
                let layout = Layout::new(&puzzle.board);
                let mut state = State::new(&layout, &puzzle.dominoes);
                for step in deduction.steps {
                    assert!(
                        state.follows(&layout, step),
                        "{difficulty:?} seed {seed}: {step:?}"
                    );
                    state.apply(&layout, step.conclusion);
                }
            }
        }
    }
}
