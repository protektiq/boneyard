//! The deduction solver, on hand-made boards and against the exact solver.

mod common;

use common::{board, grid, tray};
use engine::{
    Board, Cell, Conclusion, Deduction, Difficulty, Domino, Region, RegionStatus, Rule, Technique,
    ValueGrid, generate,
};
use rand_chacha::ChaCha8Rng;
use rand_chacha::rand_core::{Rng, SeedableRng};

const ALL: Technique = Technique::Contradiction;

fn placed(deduction: &Deduction) -> Vec<engine::Placement> {
    deduction
        .steps
        .iter()
        .filter_map(|step| match step.conclusion {
            Conclusion::Place(placement) => Some(placement),
            _ => None,
        })
        .collect()
}

/// Panics if a step rules out something that a solution has.
fn assert_holds(deduction: &Deduction, solution: &ValueGrid, context: &str) {
    for step in &deduction.steps {
        match step.conclusion {
            Conclusion::Place(placement) => {
                for (cell, value) in placement.halves() {
                    assert_eq!(solution[&cell], value, "{context}: {step:?}");
                }
            }
            Conclusion::RuleOut { cell, values } => {
                assert_eq!(values & (1 << solution[&cell]), 0, "{context}: {step:?}");
            }
            // These are about where dominoes lie, which a value grid does not
            // record.
            Conclusion::Separate(..) | Conclusion::Together(..) | Conclusion::Not(_) => {}
        }
    }
}

#[test]
fn a_unique_board_is_finished_step_by_step() {
    let unique = board(
        &["AAA", "BCD"],
        &[
            ('A', Rule::AllEqual),
            ('B', Rule::Sum(0)),
            ('C', Rule::Sum(1)),
            ('D', Rule::Sum(5)),
        ],
    );
    let deduction = unique.deduce(&tray("40 41 45"), ALL);
    assert!(deduction.solved);
    assert_holds(&deduction, &grid(&["444", "015"]), "unique");
    let statuses = unique.check(&placed(&deduction)).unwrap();
    assert!(statuses.iter().all(|&s| s == RegionStatus::Met));
}

#[test]
fn an_ambiguous_board_is_left_unfinished() {
    let ambiguous = board(&["AABB"], &[('A', Rule::AllEqual), ('B', Rule::Sum(7))]);
    assert!(!ambiguous.deduce(&tray("33 25"), ALL).solved);
}

#[test]
fn an_impossible_board_is_left_unfinished() {
    let impossible = board(&["AB", "CC"], &[('A', Rule::Sum(6)), ('B', Rule::Sum(6))]);
    assert!(!impossible.deduce(&tray("61 23"), ALL).solved);
}

#[test]
fn input_that_cannot_be_solved_does_not_panic() {
    let pair = board(&["AA"], &[]);
    assert!(!pair.deduce(&[], ALL).solved);
    for rows in [&["AAA"][..], &["A.A"]] {
        assert!(!board(rows, &[]).deduce(&tray("12 34"), ALL).solved);
    }
    for rule in [
        Rule::Sum(u32::MAX),
        Rule::GreaterThan(u32::MAX),
        Rule::LessThan(0),
    ] {
        let deduction = board(&["AA"], &[('A', rule)]).deduce(&tray("66"), ALL);
        assert!(!deduction.solved);
    }
}

#[test]
fn a_sum_limit_names_its_region() {
    // Only a 6 and a 6 reach 12.
    let limited = board(&["AA"], &[('A', Rule::Sum(12))]);
    let deduction = limited.deduce(&tray("66"), ALL);
    assert!(deduction.solved);
    // There is one domino and one place for it.
    assert_eq!(deduction.hardest(), Some(Technique::OnlyFit));

    let split = board(&["AABB"], &[('A', Rule::Sum(12))]);
    let deduction = split.deduce(&tray("66 12"), ALL);
    let limit = deduction
        .steps
        .iter()
        .find(|step| step.technique == Technique::RegionLimit)
        .unwrap();
    assert_eq!(limit.region, Some(0));
}

#[test]
fn no_step_is_harder_than_allowed() {
    let unique = board(&["AAA", "BCD"], &[('B', Rule::Sum(0))]);
    for hardest in [
        Technique::OnlyFit,
        Technique::NoRoom,
        Technique::RegionLimit,
        Technique::OnlySpot,
        Technique::TrayCount,
        Technique::Contradiction,
    ] {
        let deduction = unique.deduce(&tray("40 41 45"), hardest);
        assert!(deduction.hardest() <= Some(hardest), "{hardest:?}");
    }
}

#[test]
fn steps_never_rule_out_a_solution_of_a_random_board() {
    let mut rng = ChaCha8Rng::seed_from_u64(7);
    let mut below = |limit: u32| rng.next_u32() % limit;
    for round in 0..3000 {
        let mut regions = std::collections::BTreeMap::<u32, Vec<Cell>>::new();
        for row in 0..2u8 {
            for col in 0..4u8 {
                regions.entry(below(5)).or_default().push(Cell { row, col });
            }
        }
        let regions = regions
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
        // Sometimes a spare domino, and often repeats.
        let dominoes: Vec<Domino> = (0..4 + below(2))
            .map(|_| Domino::new(below(4) as u8, below(4) as u8 + 3).unwrap())
            .collect();

        let solutions = board.solve(&dominoes, usize::MAX);
        let deduction = board.deduce(&dominoes, ALL);
        let context = format!("round {round}");
        for solution in &solutions {
            assert_holds(&deduction, solution, &context);
        }
        if deduction.solved {
            assert_eq!(solutions.len(), 1, "{context}");
        }
    }
}

/// Random rules rarely leave a board solvable, so this uses version 1's
/// generated boards: all solvable, many of them in more than one way.
#[test]
fn steps_never_rule_out_a_solution_of_a_generated_board() {
    let (mut finished, mut ambiguous) = (0, 0);
    for difficulty in [Difficulty::Easy, Difficulty::Medium] {
        for seed in 0..500 {
            let puzzle = generate(seed, difficulty, 1).unwrap();
            let solutions = puzzle.board.solve(&puzzle.dominoes, usize::MAX);
            let deduction = puzzle.board.deduce(&puzzle.dominoes, ALL);
            let context = format!("{difficulty:?} seed {seed}");
            for solution in &solutions {
                assert_holds(&deduction, solution, &context);
            }
            if deduction.solved {
                assert_eq!(solutions.len(), 1, "{context}");
                finished += 1;
            }
            ambiguous += u32::from(solutions.len() > 1);
        }
    }
    assert!(finished > 100, "{finished}");
    assert!(ambiguous > 100, "{ambiguous}");
}
