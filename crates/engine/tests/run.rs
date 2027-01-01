//! Locks and lifts: what moves cost in a run.

mod common;

use common::{board, tray};
use engine::{Cell, Game, MoveError, Outcome, Run, RunEnd, RunError, STARTING_LIFTS};

fn cell(row: u8, col: u8) -> Cell {
    Cell { row, col }
}

/// Room for three dominoes and then some, so the board is never full.
fn run() -> Run {
    let board = board(&["aaaa", "aaaa", "aaaa"], &[]);
    Run::new(Game::new(board, tray("12 34 56")))
}

/// A run with dominoes 0 and 1 on the board, so 0 is locked.
fn two_down() -> Run {
    let mut run = run();
    run.place(0, cell(0, 0)).expect("fits");
    run.place(1, cell(2, 0)).expect("fits");
    run
}

/// Spends every lift by moving the locked domino, which locks the other one.
fn spend_all(run: &mut Run) {
    for turn in 0..STARTING_LIFTS {
        let index = (turn % 2) as usize;
        assert!(run.is_locked(index));
        assert_eq!(run.rotate(index), Ok(Outcome::Lifted));
    }
    assert_eq!(run.lifts(), 0);
}

#[test]
fn a_run_starts_with_ten_lifts_and_nothing_locked() {
    let run = run();
    assert_eq!(run.lifts(), 10);
    assert_eq!(run.end(), None);
    assert!((0..3).all(|index| !run.is_locked(index)));
}

#[test]
fn a_domino_locks_when_the_next_one_is_placed() {
    let mut run = run();
    assert_eq!(run.place(0, cell(0, 0)), Ok(Outcome::Free));
    assert!(!run.is_locked(0));
    assert_eq!(run.place(1, cell(2, 0)), Ok(Outcome::Free));
    assert!(run.is_locked(0) && !run.is_locked(1));
    assert_eq!(run.place(2, cell(1, 2)), Ok(Outcome::Free));
    assert!(run.is_locked(0) && run.is_locked(1) && !run.is_locked(2));
    assert_eq!(run.lifts(), STARTING_LIFTS);
}

#[test]
fn the_newest_domino_turns_moves_and_lifts_for_free() {
    let mut run = two_down();
    for _ in 0..4 {
        assert_eq!(run.rotate(1), Ok(Outcome::Free));
        assert!(!run.is_locked(1));
    }
    assert_eq!(run.place(1, cell(2, 2)), Ok(Outcome::Free));
    assert_eq!(run.remove(1), Ok(Outcome::Free));
    assert_eq!(run.lifts(), STARTING_LIFTS);
    // Taking the newest back does not unlock the one before it.
    assert!(run.is_locked(0));
}

#[test]
fn a_turn_in_the_tray_is_free_and_locks_nothing() {
    let mut run = two_down();
    assert_eq!(run.rotate(2), Ok(Outcome::Free));
    assert!(!run.is_locked(1) && !run.is_locked(2));
    assert_eq!(run.lifts(), STARTING_LIFTS);
}

#[test]
fn removing_a_locked_domino_costs_one_lift() {
    let mut run = two_down();
    assert_eq!(run.remove(0), Ok(Outcome::Lifted));
    assert_eq!(run.lifts(), STARTING_LIFTS - 1);
    assert_eq!(run.game().placement(0), None);
    // Nothing new was placed, so the newest is still free.
    assert!(!run.is_locked(1));
}

#[test]
fn moving_or_turning_a_locked_domino_costs_one_lift_and_makes_it_the_newest() {
    let moves: [fn(&mut Run) -> Result<Outcome, RunError>; 2] =
        [|run| run.place(0, cell(0, 2)), |run| run.rotate(0)];
    for lift in moves {
        let mut run = two_down();
        assert_eq!(lift(&mut run), Ok(Outcome::Lifted));
        assert_eq!(run.lifts(), STARTING_LIFTS - 1);
        assert!(!run.is_locked(0) && run.is_locked(1));
        assert_eq!(run.rotate(0), Ok(Outcome::Free));
        assert_eq!(run.lifts(), STARTING_LIFTS - 1);
    }
}

#[test]
fn a_refused_or_empty_move_costs_nothing_and_locks_nothing() {
    let mut run = two_down();
    let before = run.clone();
    assert_eq!(run.place(0, cell(0, 0)), Ok(Outcome::Unchanged));
    assert_eq!(
        run.place(0, cell(2, 0)),
        Err(RunError::Move(MoveError::Overlap(cell(2, 0))))
    );
    assert_eq!(
        run.place(2, cell(0, 3)),
        Err(RunError::Move(MoveError::OffBoard))
    );
    assert_eq!(run.remove(2), Err(RunError::Move(MoveError::InTray(2))));
    assert_eq!(
        run.rotate(9),
        Err(RunError::Move(MoveError::NoSuchDomino(9)))
    );
    assert_eq!(run, before);
}

#[test]
fn needing_a_lift_with_none_left_ends_the_run() {
    let mut run = two_down();
    spend_all(&mut run);
    // The newest is still free, and a move that cannot be made ends nothing.
    assert_eq!(run.rotate(1), Ok(Outcome::Free));
    assert!(run.place(0, cell(9, 9)).is_err());
    assert_eq!(run.end(), None);

    let board = run.game().clone();
    assert_eq!(run.remove(0), Ok(Outcome::OutOfLifts));
    assert_eq!(run.end(), Some(RunEnd::OutOfLifts));
    assert_eq!(run.game(), &board);
    assert_eq!(run.lifts(), 0);
    assert_eq!(run.remove(1), Err(RunError::Over));
    assert_eq!(run.place(2, cell(1, 2)), Err(RunError::Over));
    assert_eq!(run.rotate(2), Err(RunError::Over));
    assert!(!run.give_up());
    assert_eq!(run.end(), Some(RunEnd::OutOfLifts));
}

#[test]
fn a_player_can_give_up() {
    let mut run = two_down();
    assert!(run.give_up());
    assert_eq!(run.end(), Some(RunEnd::GaveUp));
    assert_eq!(run.rotate(1), Err(RunError::Over));
    assert!(!run.give_up());
}

#[test]
fn a_solved_board_is_frozen() {
    let board = board(&["aa"], &[]);
    let mut run = Run::new(Game::new(board, tray("12")));
    run.place(0, cell(0, 0)).expect("fits");
    assert!(run.game().is_solved());
    assert_eq!(run.remove(0), Err(RunError::Move(MoveError::Solved)));
    assert_eq!(run.rotate(0), Err(RunError::Move(MoveError::Solved)));
    assert_eq!(run.lifts(), STARTING_LIFTS);
}
