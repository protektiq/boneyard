//! Undo and reset, over every kind of move.

use engine::{
    Board, Cell, Difficulty, Domino, GENERATOR_VERSION, Game, History, MoveError, Region,
    RegionStatus, Rule, generate,
};

fn cell(row: u8, col: u8) -> Cell {
    Cell { row, col }
}

/// A three by three block and a separate strip of two cells, under one rule
/// that no arrangement of these dominoes solves.
fn open_board() -> Game {
    let cells = (0..3)
        .flat_map(|row| (0..3).map(move |col| cell(row, col)))
        .chain([cell(4, 0), cell(4, 1)])
        .collect();
    let region = Region {
        cells,
        rule: Some(Rule::Sum(99)),
    };
    let board = Board::new(vec![region]).expect("a board");
    let dominoes = [(1, 2), (3, 4)].map(|(a, b)| Domino::new(a, b).expect("a domino"));
    Game::new(board, dominoes.to_vec())
}

/// The cells under the first domino's first and second halves.
fn spots(game: &Game) -> Option<[Cell; 2]> {
    game.placement(0)
        .map(|placement| placement.halves().map(|(cell, _)| cell))
}

#[test]
fn undo_reverses_every_kind_of_move() {
    type Move = fn(&mut Game) -> Result<(), MoveError>;
    // Each move, and where it leaves the first domino.
    let moves: [(&str, Move, Option<[(u8, u8); 2]>); 8] = [
        ("turn in the tray", |game| game.rotate(1), None),
        (
            "place",
            |game| game.place(0, cell(2, 0)),
            Some([(2, 0), (2, 1)]),
        ),
        (
            "move",
            |game| game.place(0, cell(0, 0)),
            Some([(0, 0), (0, 1)]),
        ),
        ("free turn", |game| game.rotate(0), Some([(0, 0), (1, 0)])),
        (
            "turn on the second half",
            |game| game.rotate(0),
            Some([(1, 1), (1, 0)]),
        ),
        (
            "move to the strip",
            |game| game.place(0, cell(4, 1)),
            Some([(4, 1), (4, 0)]),
        ),
        (
            "flip in place",
            |game| game.rotate(0),
            Some([(4, 0), (4, 1)]),
        ),
        ("remove", |game| game.remove(0), None),
    ];
    let mut history = History::new(open_board());
    let mut states = Vec::new();
    for (name, step, leaves) in moves {
        states.push(history.game().clone());
        assert_eq!(history.act(step), Ok(true), "{name}");
        let leaves = leaves.map(|cells| cells.map(|(row, col)| cell(row, col)));
        assert_eq!(spots(history.game()), leaves, "{name}");
    }
    // Reset is a move like any other until the board is solved.
    states.push(history.game().clone());
    history.act(|game| game.place(0, cell(0, 0))).expect("fits");
    states.push(history.game().clone());
    assert!(!history.reset(), "the clock keeps running");
    assert!(history.game().placements().is_empty());
    assert_eq!(history.game().facing(1), states[9].facing(1));

    while let Some(state) = states.pop() {
        assert!(history.undo());
        assert_eq!(history.game(), &state);
    }
    assert!(!history.can_undo() && !history.undo());
}

#[test]
fn a_refused_or_empty_move_leaves_nothing_to_undo() {
    let mut history = History::new(open_board());
    assert_eq!(
        history.act(|game| game.remove(0)),
        Err(MoveError::InTray(0))
    );
    assert!(!history.can_undo() && !history.can_reset());
    history.act(|game| game.place(0, cell(0, 0))).expect("fits");
    assert_eq!(history.act(|game| game.place(0, cell(0, 0))), Ok(false));
    assert!(history.undo() && !history.undo());
}

#[test]
fn a_solved_game_is_frozen_until_it_is_reset() {
    let puzzle = generate(1, Difficulty::Easy, GENERATOR_VERSION).expect("a board");
    let mut game = Game::new(puzzle.board, puzzle.dominoes.clone());
    assert!(!game.is_solved());
    assert!(game.statuses().iter().all(|&s| s == RegionStatus::Open));
    // Turn each domino in the tray until it lies as the solution has it.
    for placement in &puzzle.solution {
        let [(a, x), (b, y)] = placement.halves();
        let index = puzzle
            .dominoes
            .iter()
            .position(|d| [(x, y), (y, x)].contains(&(d.first(), d.second())))
            .expect("in the tray");
        let (at, to) = if puzzle.dominoes[index].first() == x {
            (a, b)
        } else {
            (b, a)
        };
        let fits = (0..4).any(|_| {
            let mut trial = game.clone();
            let lands = trial.place(index, at).is_ok()
                && trial
                    .placement(index)
                    .is_some_and(|p| p.halves()[1].0 == to);
            if lands {
                game = trial;
            } else {
                game.rotate(index).expect("turns");
            }
            lands
        });
        assert!(fits);
    }
    assert!(game.is_solved());

    let mut history = History::new(game);
    assert_eq!(history.act(|game| game.remove(0)), Err(MoveError::Solved));
    assert!(!history.can_undo() && history.can_reset());
    // Reset starts over, with nothing to undo.
    assert!(history.reset());
    assert!(history.game().placements().is_empty() && !history.can_undo());
}
