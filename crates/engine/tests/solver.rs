//! The exact solver, on hand-made boards and against brute force.

use std::collections::{BTreeMap, BTreeSet};
use std::time::Instant;

use engine::{Board, Cell, Domino, Placement, Region, RegionStatus, Rule, ValueGrid};
use rand_chacha::ChaCha8Rng;
use rand_chacha::rand_core::{Rng, SeedableRng};

/// Draws a board from text. A letter names a cell's region and `.` is a hole.
/// A region with no entry in `rules` has no rule.
fn board(rows: &[&str], rules: &[(char, Rule)]) -> Board {
    let mut regions: BTreeMap<char, Vec<Cell>> = BTreeMap::new();
    for (row, line) in (0u8..).zip(rows) {
        for (col, name) in (0u8..).zip(line.chars()) {
            if name != '.' {
                regions.entry(name).or_default().push(Cell { row, col });
            }
        }
    }
    let regions = regions
        .into_iter()
        .map(|(name, cells)| Region {
            cells,
            rule: rules.iter().find(|(n, _)| *n == name).map(|&(_, r)| r),
        })
        .collect();
    Board::new(regions).unwrap()
}

/// Dominoes written as pairs of digits, such as `"16 44"`.
fn tray(text: &str) -> Vec<Domino> {
    text.split_whitespace()
        .map(|pair| {
            let halves: Vec<u8> = pair.bytes().map(|byte| byte - b'0').collect();
            Domino::new(halves[0], halves[1]).unwrap()
        })
        .collect()
}

/// A value grid written the same way as its board.
fn grid(rows: &[&str]) -> ValueGrid {
    let mut grid = ValueGrid::new();
    for (row, line) in (0u8..).zip(rows) {
        for (col, value) in (0u8..).zip(line.chars()) {
            if let Some(value) = value.to_digit(10) {
                grid.insert(Cell { row, col }, value as u8);
            }
        }
    }
    grid
}

#[test]
fn a_unique_board_has_one_solution() {
    let unique = board(
        &["AAA", "BCD"],
        &[
            ('A', Rule::AllEqual),
            ('B', Rule::Sum(0)),
            ('C', Rule::Sum(1)),
            ('D', Rule::Sum(5)),
        ],
    );
    // Every domino stands upright, so each crosses two regions.
    let found = unique.solve(&tray("40 41 45"), 10);
    assert_eq!(found, [grid(&["444", "015"])]);
}

#[test]
fn an_ambiguous_board_has_two_solutions() {
    // The 2 and the 5 can sit either way round in B.
    let ambiguous = board(&["AABB"], &[('A', Rule::AllEqual), ('B', Rule::Sum(7))]);
    let found = ambiguous.solve(&tray("33 25"), 10);
    assert_eq!(found, [grid(&["3325"]), grid(&["3352"])]);
}

#[test]
fn an_impossible_board_has_no_solution() {
    // Each rule can be met alone, but both need the only 6.
    let impossible = board(&["AB", "CC"], &[('A', Rule::Sum(6)), ('B', Rule::Sum(6))]);
    assert_eq!(impossible.solve(&tray("61 23"), 10), []);
}

#[test]
fn counting_stops_at_the_limit() {
    let open = board(&["AAAA"], &[]);
    let dominoes = tray("12 34");
    assert_eq!(open.solve(&dominoes, 3).len(), 3);
    assert_eq!(open.solve(&dominoes, 100).len(), 8);
    assert_eq!(open.solve(&dominoes, 0), []);
}

#[test]
fn one_value_grid_counts_once_however_the_dominoes_lie() {
    // Two across or two down, and either domino in either place.
    let square = board(&["AA", "AA"], &[('A', Rule::AllEqual)]);
    assert_eq!(square.solve(&tray("33 33"), 10), [grid(&["33", "33"])]);
}

#[test]
fn spare_dominoes_may_be_left_over_but_too_few_cannot_cover() {
    let pair = board(&["AA"], &[('A', Rule::Sum(3))]);
    assert_eq!(pair.solve(&tray("66 12"), 10).len(), 2);
    assert_eq!(pair.solve(&[], 10), []);
}

#[test]
fn boards_that_cannot_be_tiled_have_no_solution() {
    for rows in [&["AAA"][..], &["A.A"], &["AAA", ".A."]] {
        assert_eq!(board(rows, &[]).solve(&tray("12 34 56"), 10), []);
    }
}

#[test]
fn extreme_rule_targets_do_not_overflow() {
    for rule in [
        Rule::Sum(u32::MAX),
        Rule::GreaterThan(u32::MAX),
        Rule::LessThan(0),
    ] {
        assert_eq!(board(&["AA"], &[('A', rule)]).solve(&tray("66"), 10), []);
    }
    let all_different = board(&["AAAAAAAA"], &[('A', Rule::AllDifferent)]);
    assert_eq!(all_different.solve(&tray("01 23 45 60"), 10), []);
}

/// Every value grid, found by trying every arrangement and asking the rule
/// checker.
fn brute_force(board: &Board, dominoes: &[Domino]) -> BTreeSet<ValueGrid> {
    fn step(
        board: &Board,
        cells: &[Cell],
        dominoes: &[Domino],
        used: &mut [bool],
        placed: &mut Vec<Placement>,
        found: &mut BTreeSet<ValueGrid>,
    ) {
        let covered: BTreeSet<Cell> = placed
            .iter()
            .flat_map(|p| p.halves().map(|(cell, _)| cell))
            .collect();
        let Some(&first) = cells.iter().find(|c| !covered.contains(c)) else {
            let statuses = board.check(placed).unwrap();
            if statuses.iter().all(|&s| s == RegionStatus::Met) {
                found.insert(placed.iter().flat_map(|p| p.halves()).collect());
            }
            return;
        };
        for &second in cells {
            if !first.is_beside(second) || covered.contains(&second) {
                continue;
            }
            for index in 0..dominoes.len() {
                if used[index] {
                    continue;
                }
                used[index] = true;
                let domino = dominoes[index];
                for (a, b) in [(first, second), (second, first)] {
                    placed.push(Placement::new(domino, a, b).unwrap());
                    step(board, cells, dominoes, used, placed, found);
                    placed.pop();
                }
                used[index] = false;
            }
        }
    }

    let cells: Vec<Cell> = board
        .regions()
        .iter()
        .flat_map(|r| r.cells.iter().copied())
        .collect();
    let mut found = BTreeSet::new();
    step(
        board,
        &cells,
        dominoes,
        &mut vec![false; dominoes.len()],
        &mut Vec::new(),
        &mut found,
    );
    found
}

#[test]
fn the_solver_agrees_with_brute_force_on_random_boards() {
    let mut rng = ChaCha8Rng::seed_from_u64(5);
    let mut below = |limit: u32| rng.next_u32() % limit;
    let mut solvable = 0;
    for round in 0..200 {
        let mut regions: BTreeMap<u32, Vec<Cell>> = BTreeMap::new();
        for row in 0..2u8 {
            for col in 0..4u8 {
                regions.entry(below(4)).or_default().push(Cell { row, col });
            }
        }
        let regions: Vec<Region> = regions
            .into_values()
            .map(|cells| {
                let size = cells.len() as u32;
                let rule = match below(6) {
                    0 => Some(Rule::Sum(below(4 * size + 1))),
                    1 => Some(Rule::GreaterThan(below(4 * size + 1))),
                    2 => Some(Rule::LessThan(below(4 * size + 1))),
                    3 => Some(Rule::AllEqual),
                    4 => Some(Rule::AllDifferent),
                    _ => None,
                };
                Region { cells, rule }
            })
            .collect();
        let board = Board::new(regions).unwrap();
        // Few distinct values and sometimes a spare, so repeats are common.
        let dominoes: Vec<Domino> = (0..4 + below(2))
            .map(|_| Domino::new(below(4) as u8, below(4) as u8 + 3).unwrap())
            .collect();

        let expected = brute_force(&board, &dominoes);
        let found = board.solve(&dominoes, usize::MAX);
        assert_eq!(found.len(), expected.len(), "round {round}");
        assert_eq!(
            found.into_iter().collect::<BTreeSet<_>>(),
            expected,
            "round {round}"
        );
        solvable += u32::from(!expected.is_empty());
    }
    assert!((30..170).contains(&solvable), "{solvable}");
}

#[test]
#[cfg_attr(debug_assertions, ignore = "timed in release mode only")]
fn a_fourteen_domino_board_is_solved_in_under_100_ms() {
    let large = board(
        &["ABCCDEF", "GGHIJKK", "LMNIJOP", "QQNRSST"],
        &[
            ('A', Rule::Sum(6)),
            ('B', Rule::Sum(1)),
            ('C', Rule::Sum(4)),
            ('D', Rule::Sum(3)),
            ('E', Rule::Sum(5)),
            ('F', Rule::Sum(1)),
            ('G', Rule::Sum(8)),
            ('H', Rule::Sum(4)),
            ('I', Rule::Sum(6)),
            ('J', Rule::Sum(9)),
            ('K', Rule::Sum(3)),
            ('L', Rule::Sum(6)),
            ('M', Rule::Sum(0)),
            ('N', Rule::Sum(8)),
            ('O', Rule::Sum(6)),
            ('P', Rule::Sum(2)),
            ('Q', Rule::AllEqual),
            ('R', Rule::Sum(4)),
            ('S', Rule::Sum(1)),
            ('T', Rule::Sum(0)),
        ],
    );
    let dominoes = tray("61 44 03 52 11 66 20 55 31 40 62 33 54 10");

    // A limit of 2 proves there is no second solution, so the whole tree is
    // searched.
    let start = Instant::now();
    let found = large.solve(&dominoes, 2);
    let taken = start.elapsed();

    println!("solved in {taken:?}");
    assert_eq!(found, [grid(&["6140351", "6245521", "6031462", "3354010"])]);
    assert!(taken.as_millis() < 100, "{taken:?}");
}
