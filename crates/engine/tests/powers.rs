//! Powers: one of three is chosen after each board, and none of them can make
//! a solvable board unsolvable.

mod common;

use std::collections::BTreeSet;

use common::{board, tray};
use engine::{
    Cell, Difficulty, Domino, Fog, GAINED_LIFTS, GENERATOR_VERSION, Game, Half, MoveError, Outcome,
    POWERS, Power, PowerError, RUN_BOARDS, Rule, Run, RunEnd, RunError, STARTING_LIFTS, generate,
    power_offer,
};

fn cell(row: u8, col: u8) -> Cell {
    Cell { row, col }
}

/// A one-domino board, and the move that solves it.
fn small() -> Game {
    Game::new(board(&["aa"], &[]), tray("12"))
}

/// A seed and board number whose offer holds this power.
fn seed_offering(power: Power) -> u64 {
    (0..)
        .find(|&seed| power_offer(seed, 1).contains(&power))
        .expect("some seed offers it")
}

/// A run on its second board, `game`, holding one of `power`.
fn holding(power: Power, game: Game) -> Run {
    let mut run = Run::new(seed_offering(power), small());
    run.place(0, cell(0, 0)).expect("fits");
    run.choose(power).expect("offered");
    run.next_board(game).expect("solved and chosen");
    run
}

/// Two regions of two cells, and room to leave them unsolved.
fn two_regions(left: Rule, right: Rule) -> Game {
    let board = board(&["aabb", "cccc"], &[('a', left), ('b', right)]);
    Game::new(board, tray("34 55 00 11"))
}

fn open() -> Game {
    let board = board(&["aaaa", "aaaa", "aaaa"], &[]);
    Game::new(board, tray("12 34 56"))
}

#[test]
fn each_offer_is_three_different_powers_and_every_power_turns_up() {
    let mut seen = BTreeSet::new();
    for seed in 0..50 {
        for number in 1..RUN_BOARDS {
            let offer = power_offer(seed, number);
            assert_eq!(offer, power_offer(seed, number));
            let distinct: BTreeSet<Power> = offer.into_iter().collect();
            assert_eq!(distinct.len(), 3);
            seen.extend(distinct);
        }
    }
    assert_eq!(seen, POWERS.into_iter().collect());
}

#[test]
fn a_solved_board_offers_a_choice_that_must_be_made_once() {
    let mut run = Run::new(5, small());
    assert_eq!(run.offer(), None);
    assert_eq!(run.choose(power_offer(5, 1)[0]), Err(RunError::NotSolved));
    run.place(0, cell(0, 0)).expect("fits");
    let offer = run.offer().expect("solved");
    assert_eq!(offer, power_offer(5, 1));
    assert_eq!(run.next_board(small()), Err(RunError::NotChosen));
    let other = POWERS
        .into_iter()
        .find(|power| !offer.contains(power))
        .expect("two are not offered");
    assert_eq!(run.choose(other), Err(RunError::NotOffered));
    assert_eq!(run.choose(offer[0]), Ok(()));
    assert_eq!(run.offer(), None);
    assert_eq!(run.choose(offer[1]), Err(RunError::NotOffered));
    assert_eq!(run.next_board(small()), Ok(()));
}

#[test]
fn an_ended_run_offers_nothing() {
    let mut run = Run::new(5, small());
    run.place(0, cell(0, 0)).expect("fits");
    assert!(run.give_up());
    assert_eq!(run.offer(), None);
    assert_eq!(run.choose(power_offer(5, 1)[0]), Err(RunError::Over));
}

#[test]
fn gaining_lifts_adds_three_at_once() {
    let run = holding(Power::GainLifts, open());
    assert_eq!(GAINED_LIFTS, 3);
    assert_eq!(run.lifts(), STARTING_LIFTS + 3);
    assert_eq!(run.held(Power::GainLifts), 0);
}

#[test]
fn a_power_not_held_is_refused() {
    let mut run = Run::new(0, open());
    assert_eq!(run.reveal(0), Err(RunError::NotHeld(Power::Reveal)));
    assert_eq!(run.relax(0), Err(RunError::NotHeld(Power::Relax)));
    assert_eq!(
        run.swap_value(0, Half::First, 6),
        Err(RunError::NotHeld(Power::SwapValue))
    );
    assert_eq!(run.unlock_board(), Err(RunError::NotHeld(Power::Unlock)));
}

#[test]
fn powers_are_refused_once_the_run_ends_or_the_board_is_solved() {
    let mut run = holding(Power::Unlock, small());
    run.place(0, cell(0, 0)).expect("fits");
    assert_eq!(run.unlock_board(), Err(RunError::Move(MoveError::Solved)));
    assert!(run.give_up());
    assert_eq!(run.unlock_board(), Err(RunError::Over));
    assert_eq!(run.held(Power::Unlock), 1);
}

#[test]
fn reveal_shows_one_fogged_rule() {
    let board = board(
        &["aa.bb"],
        &[('a', Rule::Sum(7)), ('b', Rule::AllDifferent)],
    );
    let game = Game::fogged(board, tray("34 12"), &Fog::new([0]));
    let mut run = holding(Power::Reveal, game);
    assert_eq!(
        run.reveal(9),
        Err(RunError::Power(PowerError::NoSuchRegion(9)))
    );
    assert_eq!(
        run.reveal(0),
        Err(RunError::Power(PowerError::NotHidden(0)))
    );
    assert_eq!(run.held(Power::Reveal), 1);
    assert_eq!(run.reveal(1), Ok(()));
    assert_eq!(run.game().visible_rule(1), Some(Rule::AllDifferent));
    assert_eq!(run.held(Power::Reveal), 0);
}

#[test]
fn relax_loosens_a_number_rule_by_one() {
    for (before, after) in [
        (Rule::Sum(7), Rule::Near(7)),
        (Rule::GreaterThan(7), Rule::GreaterThan(6)),
        (Rule::LessThan(7), Rule::LessThan(8)),
    ] {
        let mut run = holding(Power::Relax, two_regions(before, Rule::AllEqual));
        assert_eq!(run.relax(0), Ok(()));
        assert_eq!(run.game().visible_rule(0), Some(after));
        assert_eq!(run.held(Power::Relax), 0);
    }
}

#[test]
fn relax_refuses_what_it_cannot_loosen() {
    for (rule, error) in [
        (Rule::AllEqual, PowerError::CannotRelax(0)),
        (Rule::AllDifferent, PowerError::CannotRelax(0)),
        (Rule::Near(4), PowerError::CannotRelax(0)),
        (Rule::GreaterThan(0), PowerError::CannotRelax(0)),
    ] {
        let mut run = holding(Power::Relax, two_regions(rule, Rule::Sum(2)));
        assert_eq!(run.relax(0), Err(RunError::Power(error)));
        // The third region has no rule.
        assert_eq!(
            run.relax(2),
            Err(RunError::Power(PowerError::CannotRelax(2)))
        );
        assert_eq!(
            run.relax(3),
            Err(RunError::Power(PowerError::NoSuchRegion(3)))
        );
        assert_eq!(run.held(Power::Relax), 1);
    }
}

#[test]
fn relax_says_nothing_about_a_fogged_rule() {
    let board = board(&["aa.bb"], &[('a', Rule::Sum(7)), ('b', Rule::AllEqual)]);
    let game = Game::fogged(board, tray("34 11"), &Fog::new([]));
    let mut run = holding(Power::Relax, game);
    for region in [0, 1] {
        assert_eq!(
            run.relax(region),
            Err(RunError::Power(PowerError::Hidden(region)))
        );
    }
}

#[test]
fn relax_can_solve_a_board_and_win_the_run() {
    let mut run = Run::new(seed_offering(Power::Relax), small());
    for number in 1..RUN_BOARDS {
        run.place(0, cell(0, 0)).expect("fits");
        let offer = run.offer().expect("solved");
        run.choose(if number == 1 { Power::Relax } else { offer[0] })
            .expect("offered");
        let next = if number == RUN_BOARDS - 1 {
            Game::new(board(&["aa"], &[('a', Rule::Sum(4))]), tray("12"))
        } else {
            small()
        };
        run.next_board(next).expect("solved and chosen");
    }
    run.place(0, cell(0, 0)).expect("fits");
    assert_eq!(run.end(), None);
    assert_eq!(run.relax(0), Ok(()));
    assert!(run.game().is_solved());
    assert_eq!(run.end(), Some(RunEnd::Won));
}

#[test]
fn swap_changes_one_half_even_of_a_locked_domino() {
    let mut run = holding(Power::SwapValue, open());
    run.place(0, cell(0, 0)).expect("fits");
    run.place(1, cell(2, 0)).expect("fits");
    let lifts = run.lifts();
    assert_eq!(run.swap_value(0, Half::Second, 6), Ok(()));
    assert_eq!(run.game().dominoes()[0], Domino::new(1, 6).unwrap());
    assert_eq!(run.swapped_from(0), Domino::new(1, 2).ok());
    assert_eq!(run.held(Power::SwapValue), 0);
    // It stays where it was, and stays locked.
    assert!(run.is_locked(0) && !run.is_locked(1));
    assert_eq!(run.lifts(), lifts);
}

#[test]
fn a_swap_can_always_be_taken_back_for_free() {
    let mut run = holding(Power::SwapValue, open());
    let before = run.game().dominoes().to_vec();
    assert_eq!(
        run.swap_back(0),
        Err(RunError::Power(PowerError::NotSwapped(0)))
    );
    run.swap_value(0, Half::First, 6).expect("held");
    run.place(0, cell(0, 0)).expect("fits");
    run.place(1, cell(2, 0)).expect("fits");
    let lifts = run.lifts();
    assert_eq!(run.swap_back(0), Ok(()));
    assert_eq!(run.game().dominoes(), before);
    assert_eq!(run.swapped_from(0), None);
    assert_eq!((run.lifts(), run.held(Power::SwapValue)), (lifts, 0));
}

#[test]
fn a_swap_that_changes_nothing_is_refused() {
    let mut run = holding(Power::SwapValue, open());
    let refused = [
        (9, 1, RunError::Move(MoveError::NoSuchDomino(9))),
        (0, 7, RunError::Power(PowerError::BadValue(7))),
        (0, 1, RunError::Power(PowerError::SameValue)),
    ];
    for (index, value, error) in refused {
        assert_eq!(run.swap_value(index, Half::First, value), Err(error));
    }
    assert_eq!(run.held(Power::SwapValue), 1);
}

#[test]
fn a_swap_does_not_carry_to_the_next_board() {
    let game = Game::new(board(&["aa"], &[('a', Rule::Sum(8))]), tray("12"));
    let mut run = holding(Power::SwapValue, game);
    run.place(0, cell(0, 0)).expect("fits");
    // The swap solves the board, and so leads to the next choice.
    assert_eq!(run.swap_value(0, Half::First, 6), Ok(()));
    let offer = run.offer().expect("solved");
    run.choose(offer[0]).expect("offered");
    run.next_board(small()).expect("chosen");
    assert_eq!(run.swapped_from(0), None);
}

#[test]
fn unlock_gives_every_domino_on_the_board_one_free_change() {
    let mut run = holding(Power::Unlock, open());
    assert_eq!(
        run.unlock_board(),
        Err(RunError::Power(PowerError::NothingLocked))
    );
    run.place(0, cell(0, 0)).expect("fits");
    run.place(1, cell(2, 0)).expect("fits");
    run.place(2, cell(1, 0)).expect("fits");
    let lifts = run.lifts();
    assert_eq!(run.unlock_board(), Ok(()));
    assert_eq!(run.held(Power::Unlock), 0);
    assert!((0..3).all(|index| !run.is_locked(index)));
    assert_eq!(run.remove(0), Ok(Outcome::Free));
    assert_eq!(run.place(1, cell(0, 0)), Ok(Outcome::Free));
    // A domino placed again locks as usual.
    assert_eq!(run.place(0, cell(2, 0)), Ok(Outcome::Free));
    assert!(run.is_locked(1) && !run.is_locked(2));
    assert_eq!(run.remove(2), Ok(Outcome::Free));
    assert_eq!(run.lifts(), lifts);
    assert_eq!(run.remove(1), Ok(Outcome::Lifted));
}

/// Every use of every power on generated boards, fogged, leaves the solution
/// the board was built from, once any swap is taken back.
#[test]
fn no_power_makes_a_solvable_board_unsolvable() {
    for difficulty in [Difficulty::Easy, Difficulty::Medium, Difficulty::Hard] {
        for seed in 0..10 {
            let puzzle = generate(seed, difficulty, GENERATOR_VERSION).expect("a board");
            let fog = puzzle.fog().expect("a fair fog");
            let regions = puzzle.board.regions().len();
            let solved_by = |run: &Run| {
                let board = run.game().board();
                let statuses = board.check(&puzzle.solution).expect("legal");
                assert!(statuses.iter().all(|&s| s == engine::RegionStatus::Met));
                assert!(!board.solve(run.game().dominoes(), 1).is_empty());
            };
            let game = || Game::fogged(puzzle.board.clone(), puzzle.dominoes.clone(), &fog);

            let mut run = holding(Power::GainLifts, game());
            solved_by(&run);

            run = holding(Power::Reveal, game());
            let hidden = (0..regions).find(|&r| !run.game().is_revealed(r));
            if let Some(region) = hidden {
                run.reveal(region).expect("hidden");
                solved_by(&run);
            }

            for region in 0..regions {
                run = holding(Power::Relax, game());
                if run.relax(region).is_ok() {
                    solved_by(&run);
                }
            }

            run = holding(Power::SwapValue, game());
            let value = (puzzle.dominoes[0].first() + 1) % 7;
            run.swap_value(0, Half::First, value).expect("differs");
            run.swap_back(0).expect("swapped");
            solved_by(&run);

            run = holding(Power::Unlock, game());
            for (index, placed) in puzzle.solution.iter().take(2).enumerate() {
                let [(first, _), _] = placed.halves();
                // Any free spot will do to lock something.
                let _ = run.place(index, first);
            }
            let _ = run.unlock_board();
            solved_by(&run);
        }
    }
}
