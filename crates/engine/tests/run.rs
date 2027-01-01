//! Locks and lifts: what moves cost in a run.

mod common;

use common::{board, tray};
use engine::{
    Cell, Difficulty, GENERATOR_VERSION, Game, GenerateError, MoveError, Outcome, Puzzle,
    RUN_BOARDS, Run, RunBoard, RunEnd, RunError, STARTING_LIFTS, run_boards,
};

fn cell(row: u8, col: u8) -> Cell {
    Cell { row, col }
}

/// Room for three dominoes and then some, so the board is never full.
fn run() -> Run {
    let board = board(&["aaaa", "aaaa", "aaaa"], &[]);
    Run::new(0, Game::new(board, tray("12 34 56")))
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
    let mut run = Run::new(0, Game::new(board, tray("12")));
    run.place(0, cell(0, 0)).expect("fits");
    assert!(run.game().is_solved());
    assert_eq!(run.remove(0), Err(RunError::Move(MoveError::Solved)));
    assert_eq!(run.rotate(0), Err(RunError::Move(MoveError::Solved)));
    assert_eq!(run.lifts(), STARTING_LIFTS);
}

/// A one-domino board, and the move that solves it.
fn small() -> Game {
    Game::new(board(&["aa"], &[]), tray("12"))
}

/// Takes the first power offered, as a run must before its next board.
fn choose_one(run: &mut Run) {
    let offer = run.offer().expect("the board is solved");
    run.choose(offer[0]).expect("offered");
}

#[test]
fn solving_a_board_leads_to_the_next_with_the_same_lifts() {
    let mut run = two_down();
    assert_eq!(run.rotate(0), Ok(Outcome::Lifted));
    assert_eq!(run.next_board(small()), Err(RunError::NotSolved));

    let mut run = Run::new(0, small());
    assert_eq!(run.board_number(), 1);
    run.place(0, cell(0, 0)).expect("fits");
    assert_eq!(run.end(), None);
    choose_one(&mut run);
    let board = board(&["aaaa"], &[]);
    assert_eq!(run.next_board(Game::new(board, tray("12 34"))), Ok(()));
    assert_eq!(run.board_number(), 2);
    assert!(run.lifts() >= STARTING_LIFTS);
    assert!(!run.is_locked(0));
}

#[test]
fn lifts_spent_on_one_board_stay_spent_on_the_next() {
    let board = board(&["aaaa"], &[]);
    let mut run = Run::new(0, Game::new(board, tray("12 34")));
    run.place(0, cell(0, 0)).expect("fits");
    run.place(1, cell(0, 2)).expect("fits");
    // Solved, so nothing more can move.
    assert_eq!(run.remove(0), Err(RunError::Move(MoveError::Solved)));

    let mut run = two_down();
    assert_eq!(run.remove(0), Ok(Outcome::Lifted));
    assert_eq!(run.remove(1), Ok(Outcome::Free));
    assert_eq!(run.lifts(), STARTING_LIFTS - 1);
}

#[test]
fn solving_the_eighth_board_wins_the_run() {
    let mut run = Run::new(0, small());
    for number in 1..RUN_BOARDS {
        assert_eq!(run.board_number(), number);
        run.place(0, cell(0, 0)).expect("fits");
        assert_eq!(run.end(), None);
        choose_one(&mut run);
        run.next_board(small()).expect("solved");
    }
    run.place(0, cell(0, 0)).expect("fits");
    assert_eq!(run.end(), Some(RunEnd::Won));
    assert_eq!(run.next_board(small()), Err(RunError::Over));
    assert_eq!(run.remove(0), Err(RunError::Over));
    assert!(!run.give_up());
}

#[test]
fn a_run_that_has_ended_has_no_next_board() {
    let mut run = Run::new(0, small());
    run.place(0, cell(0, 0)).expect("fits");
    assert!(run.give_up());
    assert_eq!(run.next_board(small()), Err(RunError::Over));
}

fn plan(seed: u64) -> Vec<RunBoard> {
    run_boards(seed, GENERATOR_VERSION).expect("a current version")
}

#[test]
fn a_run_has_eight_boards_of_rising_difficulty_ending_in_a_boss() {
    let boards = plan(7);
    assert_eq!(boards.len(), RUN_BOARDS as usize);
    let rank: Vec<(u8, bool, bool)> = boards
        .iter()
        .map(|b| (b.difficulty as u8, b.boss, b.fogged))
        .collect();
    assert!(rank.windows(2).all(|pair| pair[0].0 <= pair[1].0));
    assert_eq!(boards[0].difficulty, Difficulty::Easy);
    assert_eq!(boards[7].difficulty, Difficulty::Hard);
    assert!(boards[7].boss && boards[..7].iter().all(|b| !b.boss));
    // Some boards have fog, the boss among them, and the first does not.
    assert!(!boards[0].fogged && boards[7].fogged);
}

#[test]
fn the_run_seed_decides_the_boards() {
    assert_eq!(plan(7), plan(7));
    let seeds: std::collections::BTreeSet<u64> =
        (0..50).flat_map(plan).map(|board| board.seed).collect();
    assert_eq!(seeds.len(), 50 * RUN_BOARDS as usize);
}

#[test]
fn a_run_needs_a_generator_that_can_shape_its_boss() {
    for version in [0, 1, GENERATOR_VERSION + 1] {
        assert_eq!(run_boards(7, version), Err(GenerateError::Version(version)));
    }
}

#[test]
fn a_built_board_is_fogged_or_not_as_planned_and_the_boss_is_largest() {
    let boards = plan(7);
    let built: Vec<_> = boards.iter().map(|b| b.build().expect("builds")).collect();
    for (planned, built) in boards.iter().zip(&built) {
        assert_eq!(built.fog.is_some(), planned.fogged);
        assert_eq!(built.puzzle.difficulty, planned.difficulty);
        let game = built.game();
        let hidden = (0..game.board().regions().len()).any(|r| !game.is_revealed(r));
        assert_eq!(hidden, planned.fogged);
    }
    let size = |puzzle: &Puzzle| puzzle.dominoes.len();
    let boss = size(&built[7].puzzle);
    assert!(built[..7].iter().all(|b| size(&b.puzzle) < boss));
}
