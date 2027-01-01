//! The seeded generator: every board it makes can be solved by logic, one way.

use std::collections::{BTreeMap, BTreeSet};

use engine::{
    Cell, Difficulty, GENERATOR_VERSION, GenerateError, Puzzle, RegionStatus, Technique, generate,
};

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

/// Runs `check` on seeds 0 to 999, shared between the processor's cores.
fn for_a_thousand_seeds(check: impl Fn(u64) + Sync) {
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get() as u64);
    std::thread::scope(|scope| {
        for first in 0..threads {
            let check = &check;
            scope.spawn(move || (first..1000).step_by(threads as usize).for_each(check));
        }
    });
}

#[test]
fn a_thousand_boards_per_difficulty_have_one_solution_that_logic_finds() {
    for (difficulty, count, rows, cols) in LEVELS {
        for_a_thousand_seeds(|seed| {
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

            // One value grid, and it is the recorded solution's.
            let grid = puzzle.solution.iter().flat_map(|p| p.halves()).collect();
            assert_eq!(puzzle.board.solve(&puzzle.dominoes, 2), [grid], "{context}");

            // The steps needed are the ones the difficulty asks for.
            let (needed, allowed) = difficulty.steps();
            let deduction = puzzle.board.deduce(&puzzle.dominoes, allowed);
            assert!(deduction.solved, "{context}");
            assert!(deduction.hardest() >= Some(needed), "{context}");
            let supposed = deduction
                .steps
                .iter()
                .filter(|step| step.technique == Technique::Contradiction)
                .count();
            assert!(supposed <= 1, "{context}");
        });
    }
}

#[test]
fn harder_levels_need_harder_steps() {
    let levels = LEVELS.map(|(difficulty, ..)| difficulty.steps());
    for pair in levels.windows(2) {
        assert!(pair[0].1 < pair[1].0, "{levels:?}");
    }
    // Easier steps alone get stuck, so the level is not just the board's size.
    for seed in 0..50 {
        for (difficulty, below) in [
            (Difficulty::Medium, Technique::RegionLimit),
            (Difficulty::Hard, Technique::TrayCount),
        ] {
            let puzzle = make(seed, difficulty);
            let deduction = puzzle.board.deduce(&puzzle.dominoes, below);
            assert!(!deduction.solved, "{difficulty:?} seed {seed}");
        }
    }
}

#[test]
fn version_1_boards_can_still_be_built() {
    for (difficulty, ..) in LEVELS {
        let puzzle = generate(3, difficulty, 1).unwrap();
        assert_eq!(puzzle.generator_version, 1);
        let statuses = puzzle.board.check(&puzzle.solution).unwrap();
        assert!(statuses.iter().all(|&s| s == RegionStatus::Met));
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
                Some(engine::Rule::Near(_)) => panic!("no board is generated with a relaxed rule"),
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
