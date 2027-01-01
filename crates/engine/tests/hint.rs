//! Hints: a mistake is pointed at first, and otherwise the next deduction.

mod common;

use std::collections::BTreeSet;

use common::{board, tray};
use engine::{
    Cell, Conclusion, Difficulty, GENERATOR_VERSION, Game, Half, Hint, Power, Puzzle, Rule, Run,
    RunError, STARTING_LIFTS, Step, Technique, generate, power_offer,
};

const DIFFICULTIES: [Difficulty; 3] = [Difficulty::Easy, Difficulty::Medium, Difficulty::Hard];

fn cell(row: u8, col: u8) -> Cell {
    Cell { row, col }
}

fn puzzle(seed: u64, difficulty: Difficulty) -> Puzzle {
    generate(seed, difficulty, GENERATOR_VERSION).expect("a board")
}

/// Whether the dominoes that are down can all stay where they are.
fn can_finish(game: &Game) -> bool {
    let placed = game.placements();
    !(game.board())
        .solve_from(game.dominoes(), &placed, 1)
        .is_empty()
}

/// Puts a domino from the tray so that it shows `x` on `a` and `y` on `b`, if
/// it can.
fn put(game: &Game, index: usize, a: Cell, x: u8, b: Cell, y: u8) -> Option<Game> {
    let mut tray = game.clone();
    for _ in 0..4 {
        for at in [a, b] {
            let mut next = tray.clone();
            if next.place(index, at).is_ok() {
                let placed = next.placement(index).expect("down").halves();
                if [(a, x), (b, y)].iter().all(|half| placed.contains(half)) {
                    return Some(next);
                }
            }
        }
        tray.rotate(index).expect("turns");
    }
    None
}

/// Does what a deduction's last step says.
fn follow(game: &Game, step: Step) -> Game {
    match step.conclusion {
        Conclusion::Place(placement) => {
            let [(a, x), (b, y)] = placement.halves();
            (0..game.dominoes().len())
                .filter(|&index| game.placement(index).is_none())
                .find_map(|index| put(game, index, a, x, b, y))
                .expect("the domino is in the tray")
        }
        Conclusion::Together(domino, a, b) => {
            let (x, y) = (domino.first(), domino.second());
            (0..game.dominoes().len())
                .filter(|&index| game.placement(index).is_none())
                .flat_map(|index| [put(game, index, a, x, b, y), put(game, index, a, y, b, x)])
                .flatten()
                .find(can_finish)
                .expect("one way round works")
        }
        other => panic!("a hint cannot end in {other:?}"),
    }
}

#[test]
fn following_hints_solves_every_board_reading_only_rules_that_show() {
    let mut techniques = BTreeSet::new();
    for difficulty in DIFFICULTIES {
        for seed in 0..40 {
            let puzzle = puzzle(seed, difficulty);
            let fog = puzzle.fog().expect("a fair fog");
            let plain = Game::new(puzzle.board.clone(), puzzle.dominoes.clone());
            let fogged = Game::fogged(puzzle.board.clone(), puzzle.dominoes.clone(), &fog);
            for mut game in [plain, fogged] {
                while !game.is_solved() {
                    let Some(Hint::Deduce(steps)) = game.hint() else {
                        panic!("{difficulty:?} seed {seed}: no deduction");
                    };
                    // The first step reads only what the player can see.
                    if let Some(region) = steps[0].region {
                        assert!(game.is_revealed(region), "{difficulty:?} seed {seed}");
                    }
                    techniques.extend(steps.iter().map(|step| step.technique));
                    game = follow(&game, *steps.last().expect("a step"));
                }
                assert_eq!(game.hint(), None);
            }
        }
    }
    assert_eq!(techniques.len(), 6, "{techniques:?}");
    assert!(techniques.contains(&Technique::Contradiction));
}

#[test]
fn a_mistake_is_pointed_at_before_anything_else() {
    // Both pairs add up to 7, and only one way.
    let rules = [('a', Rule::Sum(7)), ('b', Rule::Sum(2))];
    let mut game = Game::new(board(&["aa", "bb"], &rules), tray("34 11"));
    assert!(matches!(game.hint(), Some(Hint::Deduce(_))));
    // The 1 and 1 on the region that needs 7.
    game.place(1, cell(0, 0)).expect("fits");
    assert_eq!(game.hint(), Some(Hint::Lift(1)));
}

#[test]
fn every_wrong_domino_is_found_however_many_there_are() {
    for difficulty in DIFFICULTIES {
        for seed in 0..25 {
            let puzzle = puzzle(seed, difficulty);
            let mut game = Game::new(puzzle.board, puzzle.dominoes);
            // Set every domino down wherever it first fits.
            let cells: Vec<Cell> = (game.board().regions().iter())
                .flat_map(|region| region.cells.clone())
                .collect();
            for index in 0..game.dominoes().len() {
                'search: for _ in 0..4 {
                    for &at in &cells {
                        if game.place(index, at).is_ok() {
                            break 'search;
                        }
                    }
                    game.rotate(index).expect("turns");
                }
            }
            let mut lifted = 0;
            while !can_finish(&game) {
                let Some(Hint::Lift(index)) = game.hint() else {
                    panic!("{difficulty:?} seed {seed}: a mistake went unnoticed");
                };
                game.remove(index).expect("it is down");
                lifted += 1;
                assert!(lifted <= game.dominoes().len());
            }
            if !game.is_solved() {
                assert!(matches!(game.hint(), Some(Hint::Deduce(_))));
            }
        }
    }
}

#[test]
fn a_board_with_many_answers_still_gets_a_hint() {
    let game = Game::new(board(&["aaaa", "aaaa"], &[]), tray("12 34 56 00"));
    assert!(matches!(game.hint(), Some(Hint::Try(_))));
}

/// A one-domino board, and a run on it.
fn small_run() -> Run {
    let rules = [('a', Rule::Sum(1)), ('b', Rule::Sum(2))];
    Run::new(1, Game::new(board(&["ab"], &rules), tray("12")))
}

#[test]
fn a_hint_in_a_run_costs_a_lift() {
    let mut run = small_run();
    assert!(matches!(run.hint(), Ok(Hint::Deduce(_))));
    assert_eq!(run.lifts(), STARTING_LIFTS - 1);
    for left in (0..STARTING_LIFTS - 1).rev() {
        run.hint().expect("a lift to spend");
        assert_eq!(run.lifts(), left);
    }
    // Asking with none left is refused, and does not end the run.
    assert_eq!(run.hint(), Err(RunError::NoLifts));
    assert_eq!(run.end(), None);
}

#[test]
fn no_hint_once_the_board_is_solved_or_the_run_is_over() {
    let mut run = small_run();
    run.place(0, cell(0, 0)).expect("fits");
    assert!(run.hint().is_err());
    assert_eq!(run.lifts(), STARTING_LIFTS);

    let mut run = small_run();
    run.give_up();
    assert_eq!(run.hint(), Err(RunError::Over));
    assert_eq!(run.lifts(), STARTING_LIFTS);
}

#[test]
fn a_swap_that_leaves_no_answer_is_the_mistake() {
    let seed = (0..)
        .find(|&seed| power_offer(seed, 1).contains(&Power::SwapValue))
        .expect("some seed offers it");
    let mut run = Run::new(seed, Game::new(board(&["aa"], &[]), tray("12")));
    run.place(0, cell(0, 0)).expect("fits");
    run.choose(Power::SwapValue).expect("offered");
    let rules = [('a', Rule::Sum(3))];
    let next = Game::new(board(&["aa"], &rules), tray("12"));
    run.next_board(next).expect("solved and chosen");
    run.swap_value(0, Half::First, 6).expect("held");
    assert_eq!(run.hint(), Ok(Hint::SwapBack(0)));
}
