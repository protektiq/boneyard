//! Fog: which rules show, when they are revealed, and which fog boards are fair.

mod common;

use std::collections::BTreeSet;

use common::{board, tray};
use engine::{
    Board, Cell, Conclusion, Difficulty, Fog, FogError, GENERATOR_VERSION, Game, History, Rule,
    Technique, generate,
};

const ALL: Technique = Technique::Contradiction;

fn at(row: u8, col: u8) -> Cell {
    Cell { row, col }
}

/// Regions A to D are numbered 0 to 3.
fn row_of_four() -> Board {
    board(
        &["ABCC"],
        &[
            ('A', Rule::Sum(1)),
            ('B', Rule::Sum(2)),
            ('C', Rule::Sum(12)),
        ],
    )
}

fn revealed(game: &Game) -> Vec<usize> {
    (0..game.board().regions().len())
        .filter(|&region| game.is_revealed(region))
        .collect()
}

/// Five regions along a row, with two dominoes to move about.
fn foggy_game(lit: &[usize]) -> Game {
    let board = board(
        &["ABCDEE"],
        &[
            ('A', Rule::Sum(1)),
            ('B', Rule::Sum(2)),
            ('C', Rule::Sum(3)),
            ('D', Rule::Sum(4)),
            ('E', Rule::Sum(5)),
        ],
    );
    Game::fogged(board, tray("12 34 56"), &Fog::new(lit.iter().copied()))
}

#[test]
fn only_lit_rules_show_at_the_start() {
    let game = foggy_game(&[2]);
    assert_eq!(revealed(&game), [2]);
    assert_eq!(game.visible_rule(2), Some(Rule::Sum(3)));
    assert_eq!(game.visible_rule(0), None);
    assert_eq!(game.visible_rule(99), None);
    assert!(!game.is_revealed(99));
}

#[test]
fn a_game_without_fog_shows_every_rule() {
    let game = Game::new(row_of_four(), tray("12 66"));
    assert_eq!(revealed(&game), [0, 1, 2]);
    assert_eq!(game.visible_rule(1), Some(Rule::Sum(2)));
}

#[test]
fn a_domino_reveals_the_regions_it_is_in_or_beside() {
    let mut game = foggy_game(&[]);
    // On B and C: beside A and D, two cells from E.
    game.place(0, at(0, 1)).unwrap();
    assert_eq!(revealed(&game), [0, 1, 2, 3]);
}

#[test]
fn a_corner_is_not_beside() {
    let board = board(&["AAB", "CCD"], &[('B', Rule::Sum(1)), ('D', Rule::Sum(2))]);
    let mut game = Game::fogged(board, tray("12"), &Fog::new([]));
    game.place(0, at(0, 0)).unwrap();
    // A and C are regions 0 and 2. D, region 3, touches the domino only at a
    // corner.
    assert_eq!(revealed(&game), [0, 1, 2]);
}

#[test]
fn turning_a_domino_can_reveal_a_rule() {
    let board = board(&["AA.", "A..", "B.."], &[('B', Rule::Sum(1))]);
    let mut game = Game::fogged(board, tray("12"), &Fog::new([]));
    game.place(0, at(0, 0)).unwrap();
    assert!(!game.is_revealed(1));
    game.rotate(0).unwrap();
    assert!(game.is_revealed(1));
}

#[test]
fn a_revealed_rule_stays_revealed() {
    let mut game = foggy_game(&[]);
    game.place(0, at(0, 0)).unwrap();
    assert_eq!(revealed(&game), [0, 1, 2]);
    game.place(0, at(0, 4)).unwrap();
    assert_eq!(revealed(&game), [0, 1, 2, 3, 4]);
    game.remove(0).unwrap();
    assert_eq!(revealed(&game), [0, 1, 2, 3, 4]);
}

#[test]
fn a_refused_move_reveals_nothing() {
    let mut game = foggy_game(&[]);
    assert!(game.place(0, at(0, 5)).is_err());
    assert_eq!(revealed(&game), [0usize; 0]);
}

#[test]
fn undo_and_reset_hide_nothing() {
    let mut history = History::new(foggy_game(&[]));
    history.act(|game| game.place(0, at(0, 0))).unwrap();
    assert!(history.undo());
    assert!(history.game().placements().is_empty());
    assert_eq!(revealed(history.game()), [0, 1, 2]);

    history.act(|game| game.place(0, at(0, 4))).unwrap();
    history.reset();
    assert_eq!(revealed(history.game()), [0, 1, 2, 3, 4]);
    assert!(history.undo());
    assert_eq!(revealed(history.game()), [0, 1, 2, 3, 4]);
}

#[test]
fn a_fair_fog_board_is_finished_from_what_it_shows() {
    // Only C shows. The double six goes there, which reveals B beside it, and
    // B says which way round the other domino goes.
    let board = row_of_four();
    let deduction = board
        .check_fog(&Fog::new([2]), &tray("12 66"), ALL)
        .unwrap();
    assert!(deduction.solved);
    let placed = deduction
        .steps
        .iter()
        .position(|step| matches!(step.conclusion, Conclusion::Place(_)))
        .unwrap();
    let reads_b = deduction
        .steps
        .iter()
        .position(|step| step.region == Some(1))
        .unwrap();
    assert!(placed < reads_b);
}

#[test]
fn a_board_that_needs_a_guess_is_rejected() {
    // With every rule showing, logic finishes this board. With only C showing,
    // A is the one rule that says which way round the other domino goes, and
    // nothing certain is ever put beside it.
    let board = board(&["ABCC"], &[('A', Rule::Sum(1)), ('C', Rule::Sum(12))]);
    let dominoes = tray("12 66");
    assert!(board.deduce(&dominoes, ALL).solved);
    let fog = Fog::new([2]);
    assert!(!board.deduce_in_fog(&fog, &dominoes, ALL).solved);
    assert_eq!(
        board.check_fog(&fog, &dominoes, ALL),
        Err(FogError::NeedsGuess)
    );
    assert!(board.check_fog(&Fog::new([0, 2]), &dominoes, ALL).is_ok());
}

#[test]
fn a_fog_board_must_start_with_a_rule_showing() {
    let board = board(&["ABCC"], &[('C', Rule::Sum(12))]);
    let dominoes = tray("11 66");
    for lit in [&[][..], &[0, 1]] {
        let fog = Fog::new(lit.iter().copied());
        assert_eq!(
            board.check_fog(&fog, &dominoes, ALL),
            Err(FogError::NothingVisible)
        );
    }
    assert!(board.check_fog(&Fog::new([2]), &dominoes, ALL).is_ok());
}

#[test]
fn fog_over_a_region_that_is_not_there_is_an_error() {
    let fog = Fog::new([2, 9]);
    assert_eq!(
        row_of_four().check_fog(&fog, &tray("12 66"), ALL),
        Err(FogError::NoSuchRegion(9))
    );
}

#[test]
fn a_generated_fog_board_is_fair() {
    let seeds = 100;
    for difficulty in [Difficulty::Easy, Difficulty::Medium, Difficulty::Hard] {
        let (mut ruled, mut hidden) = (0, 0);
        for seed in 0..seeds {
            let puzzle = generate(seed, difficulty, GENERATOR_VERSION).unwrap();
            let fog = puzzle.fog().unwrap();
            assert_eq!(puzzle.fog(), Some(fog.clone()));
            let hardest = difficulty.steps().1;
            let deduction = puzzle
                .board
                .check_fog(&fog, &puzzle.dominoes, hardest)
                .unwrap();

            let regions = puzzle.board.regions();
            assert!(fog.lit().any(|region| regions[region].rule.is_some()));

            // No step reads a rule before a certain domino has revealed it.
            let mut seen: BTreeSet<usize> = fog.lit().collect();
            for step in &deduction.steps {
                if let Some(region) = step.region {
                    assert!(seen.contains(&region), "{difficulty:?} seed {seed}");
                }
                let cells = match step.conclusion {
                    Conclusion::Place(placement) => placement.halves().map(|(cell, _)| cell),
                    Conclusion::Together(_, a, b) => [a, b],
                    _ => continue,
                };
                for (index, region) in regions.iter().enumerate() {
                    let near = |&own: &Cell| cells.iter().any(|&c| c == own || c.is_beside(own));
                    if region.cells.iter().any(near) {
                        seen.insert(index);
                    }
                }
            }

            let count = regions.iter().filter(|r| r.rule.is_some()).count();
            ruled += count;
            hidden += count - fog.lit().count();
        }
        // Fog that hides little is no fog.
        println!("{difficulty:?}: {hidden} of {ruled} rules hidden");
        assert!(hidden * 4 > ruled, "{difficulty:?}: {hidden} of {ruled}");
    }
}
