//! Where a drag or an arrow key would put a domino. Whether it fits there is
//! the engine's call: each position is tried on a copy of the game.

use engine::{Cell, Direction, Game};

/// How near, in cells, a dragged domino must be to a position to snap to it.
const REACH: f64 = 0.75;

/// The two cells a domino covers with its first half on `at`.
pub fn covered(game: &Game, index: usize, at: Cell) -> Option<[Cell; 2]> {
    let mut trial = game.clone();
    trial.place(index, at).ok()?;
    let [(first, _), (second, _)] = trial.placement(index)?.halves();
    Some([first, second])
}

/// Every place the domino's first half could go, facing as it does now, in
/// reading order.
fn positions(game: &Game, index: usize) -> impl Iterator<Item = (Cell, [Cell; 2])> {
    let mut cells: Vec<Cell> = game
        .board()
        .regions()
        .iter()
        .flat_map(|region| region.cells.iter().copied())
        .collect();
    cells.sort();
    cells
        .into_iter()
        .filter_map(move |cell| Some((cell, covered(game, index, cell)?)))
}

/// Where a dragged domino would land, given the position of its middle in
/// cells from the board's top left corner.
pub fn aim(game: &Game, index: usize, x: f64, y: f64) -> Option<Cell> {
    positions(game, index)
        .map(|(at, [a, b])| {
            let middle_x = (f64::from(a.col) + f64::from(b.col) + 1.0) / 2.0;
            let middle_y = (f64::from(a.row) + f64::from(b.row) + 1.0) / 2.0;
            (at, (x - middle_x).hypot(y - middle_y))
        })
        .filter(|&(_, away)| away < REACH)
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(at, _)| at)
}

/// Where an arrow key moves a domino. From the tray, that is the first free
/// position. On the board, it is the nearest one further that way, counting a
/// step sideways double.
pub fn arrow_target(game: &Game, index: usize, way: Direction) -> Option<Cell> {
    let mut free = positions(game, index).map(|(at, _)| at);
    let Some(placement) = game.placement(index) else {
        return free.next();
    };
    let from = placement.halves()[0].0;
    free.filter_map(|to| {
        let rows = i32::from(to.row) - i32::from(from.row);
        let cols = i32::from(to.col) - i32::from(from.col);
        let (along, side) = match way {
            Direction::Right => (cols, rows),
            Direction::Down => (rows, cols),
            Direction::Left => (-cols, rows),
            Direction::Up => (-rows, cols),
        };
        (along > 0).then_some((along + 2 * side.abs(), to))
    })
    .min()
    .map(|(_, to)| to)
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use engine::{Difficulty, GENERATOR_VERSION, generate};

    use super::*;

    const WAYS: [Direction; 4] = [
        Direction::Right,
        Direction::Down,
        Direction::Left,
        Direction::Up,
    ];

    fn reachable(game: &Game, index: usize) -> BTreeSet<Cell> {
        let mut seen = BTreeSet::new();
        let mut queue = vec![game.clone()];
        while let Some(game) = queue.pop() {
            for way in WAYS {
                if let Some(cell) = arrow_target(&game, index, way)
                    && seen.insert(cell)
                {
                    let mut next = game.clone();
                    next.place(index, cell).expect("a free position");
                    queue.push(next);
                }
            }
        }
        seen
    }

    /// With the board part full, the arrows still get to every free position.
    #[test]
    fn arrow_keys_reach_every_free_position() {
        for difficulty in [Difficulty::Easy, Difficulty::Medium, Difficulty::Hard] {
            for seed in 0..25 {
                let puzzle = generate(seed, difficulty, GENERATOR_VERSION).expect("a board");
                let mut game = Game::new(puzzle.board, puzzle.dominoes);
                // Set the dominoes down wherever they first fit, one at a time.
                for index in 0..game.dominoes().len() {
                    for turn in 0..4 {
                        let free: BTreeSet<Cell> =
                            positions(&game, index).map(|(at, _)| at).collect();
                        assert_eq!(
                            reachable(&game, index),
                            free,
                            "{difficulty:?} seed {seed} domino {index} turn {turn}"
                        );
                        game.rotate(index).expect("turns");
                    }
                    if let Some(at) = arrow_target(&game, index, Direction::Right) {
                        game.place(index, at).expect("fits");
                    }
                }
            }
        }
    }

    #[test]
    fn a_drag_snaps_only_to_a_position_close_by() {
        let puzzle = generate(1, Difficulty::Easy, GENERATOR_VERSION).expect("a board");
        let game = Game::new(puzzle.board, puzzle.dominoes);
        let (at, [a, b]) = positions(&game, 0).next().expect("a position");
        let x = (f64::from(a.col) + f64::from(b.col) + 1.0) / 2.0;
        let y = (f64::from(a.row) + f64::from(b.row) + 1.0) / 2.0;
        assert_eq!(aim(&game, 0, x + 0.2, y - 0.2), Some(at));
        assert_eq!(aim(&game, 0, -3.0, -3.0), None);
    }
}
