//! Many random moves, legal or not, never leave the board in an illegal state.

use std::collections::BTreeSet;

use engine::{Board, Cell, Domino, Game, Region};
use rand_chacha::ChaCha8Rng;
use rand_chacha::rand_core::{Rng, SeedableRng};

const DOMINOES: u32 = 8;
const ROWS: u32 = 4;
const COLS: u32 = 5;

#[test]
fn random_moves_never_overlap_or_leave_the_board() {
    // Ragged edges and a hole, so there are many ways to go wrong.
    let holes = [(0, 0), (1, 2), (3, 4)];
    let cells: BTreeSet<Cell> = (0..ROWS as u8)
        .flat_map(|row| (0..COLS as u8).map(move |col| (row, col)))
        .filter(|spot| !holes.contains(spot))
        .map(|(row, col)| Cell { row, col })
        .collect();
    let board = Board::new(vec![Region {
        cells: cells.iter().copied().collect(),
        rule: None,
    }])
    .unwrap();
    let dominoes = (0..DOMINOES as u8)
        .map(|index| Domino::new(index % 7, 6).unwrap())
        .collect();
    let mut game = Game::new(board, dominoes);

    let mut rng = ChaCha8Rng::seed_from_u64(4);
    let mut below = |limit: u32| rng.next_u32() % limit;
    // Successful places, removes, and turns on the board.
    let mut done = [0u32; 3];
    for _ in 0..10_000 {
        // One past the end, to try a domino that does not exist.
        let index = below(DOMINOES + 1) as usize;
        let before = game.clone();
        let (kind, result) = match below(6) {
            0..=2 => {
                // One past each edge, to try cells off the grid.
                let at = Cell {
                    row: below(ROWS + 1) as u8,
                    col: below(COLS + 1) as u8,
                };
                (Some(0), game.place(index, at))
            }
            3 => (Some(1), game.remove(index)),
            _ => {
                let placed = game.placement(index).is_some();
                (placed.then_some(2), game.rotate(index))
            }
        };
        match result {
            Ok(()) => {
                if let Some(kind) = kind {
                    done[kind] += 1;
                }
            }
            Err(_) => assert_eq!(game, before),
        }

        let mut covered = BTreeSet::new();
        for placement in game.placements() {
            let [(first, _), (second, _)] = placement.halves();
            assert!(first.is_beside(second));
            for spot in [first, second] {
                assert!(cells.contains(&spot), "{spot:?} is off the board");
                assert!(covered.insert(spot), "{spot:?} is covered twice");
            }
        }
    }
    assert!(done.iter().all(|&count| count > 100), "{done:?}");
}
