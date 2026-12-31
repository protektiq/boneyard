//! The seeded generator: every board it makes can be solved.

use std::collections::{BTreeMap, BTreeSet};

use engine::{Cell, Difficulty, GENERATOR_VERSION, GenerateError, Puzzle, RegionStatus, generate};

const LEVELS: [(Difficulty, usize, u8, u8); 3] = [
    (Difficulty::Easy, 5, 4, 4),
    (Difficulty::Medium, 8, 5, 5),
    (Difficulty::Hard, 14, 6, 7),
];

fn make(seed: u64, difficulty: Difficulty) -> Puzzle {
    generate(seed, difficulty, GENERATOR_VERSION).unwrap()
}

fn is_connected(cells: &[Cell]) -> bool {
    let mut reached = vec![cells[0]];
    let mut next = 0;
    while next < reached.len() {
        let here = reached[next];
        for &cell in cells {
            if here.is_beside(cell) && !reached.contains(&cell) {
                reached.push(cell);
            }
        }
        next += 1;
    }
    reached.len() == cells.len()
}

/// Dominoes as low-high pairs, sorted.
fn pairs(dominoes: impl Iterator<Item = engine::Domino>) -> Vec<(u8, u8)> {
    let mut pairs: Vec<(u8, u8)> = dominoes
        .map(|d| (d.first().min(d.second()), d.first().max(d.second())))
        .collect();
    pairs.sort_unstable();
    pairs
}

#[test]
fn a_thousand_seeds_per_difficulty_all_have_a_solution() {
    for (difficulty, count, rows, cols) in LEVELS {
        for seed in 0..1000 {
            let puzzle = make(seed, difficulty);
            let context = format!("{difficulty:?} seed {seed}");

            // The recorded solution uses exactly the tray and meets every rule.
            let statuses = puzzle.board.check(&puzzle.solution).expect(&context);
            assert!(
                statuses.iter().all(|&s| s == RegionStatus::Met),
                "{context}"
            );
            assert_eq!(puzzle.dominoes.len(), count, "{context}");
            assert_eq!(
                pairs(puzzle.dominoes.iter().copied()),
                pairs(puzzle.solution.iter().map(|p| p.domino())),
                "{context}"
            );
            // A double-six set has one of each domino.
            let distinct: BTreeSet<_> =
                pairs(puzzle.dominoes.iter().copied()).into_iter().collect();
            assert_eq!(distinct.len(), count, "{context}");

            let cells: Vec<Cell> = puzzle
                .board
                .regions()
                .iter()
                .flat_map(|r| r.cells.iter().copied())
                .collect();
            assert_eq!(cells.len(), 2 * count, "{context}");
            assert!(is_connected(&cells), "{context}");
            assert!(
                cells.iter().all(|c| c.row < rows && c.col < cols),
                "{context}"
            );
            assert!(cells.iter().any(|c| c.row == 0), "{context}");
            assert!(cells.iter().any(|c| c.col == 0), "{context}");
            for region in puzzle.board.regions() {
                assert!(is_connected(&region.cells), "{context}");
            }
        }
    }
}

#[test]
fn the_exact_solver_agrees_that_easy_and_medium_boards_can_be_solved() {
    for difficulty in [Difficulty::Easy, Difficulty::Medium] {
        for seed in 0..50 {
            let puzzle = make(seed, difficulty);
            let found = puzzle.board.solve(&puzzle.dominoes, 1);
            assert_eq!(found.len(), 1, "{difficulty:?} seed {seed}");
        }
    }
}

#[test]
fn boards_use_every_kind_of_rule() {
    let mut seen = BTreeMap::new();
    for seed in 0..100 {
        for region in make(seed, Difficulty::Hard).board.regions() {
            let kind = match region.rule {
                None => "none",
                Some(engine::Rule::Sum(_)) => "sum",
                Some(engine::Rule::GreaterThan(_)) => "greater",
                Some(engine::Rule::LessThan(_)) => "less",
                Some(engine::Rule::AllEqual) => "equal",
                Some(engine::Rule::AllDifferent) => "different",
            };
            *seen.entry(kind).or_insert(0) += 1;
        }
    }
    assert_eq!(seen.len(), 6, "{seen:?}");
}

#[test]
fn a_puzzle_records_what_it_was_made_from() {
    let puzzle = make(u64::MAX, Difficulty::Medium);
    assert_eq!(puzzle.seed, u64::MAX);
    assert_eq!(puzzle.difficulty, Difficulty::Medium);
    assert_eq!(puzzle.generator_version, GENERATOR_VERSION);
    assert_eq!(puzzle, make(u64::MAX, Difficulty::Medium));
}

#[test]
fn an_unknown_generator_version_is_refused() {
    for version in [0, GENERATOR_VERSION + 1, u32::MAX] {
        assert_eq!(
            generate(1, Difficulty::Easy, version),
            Err(GenerateError::Version(version))
        );
    }
}
