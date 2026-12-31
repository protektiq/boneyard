use Direction::{Down, Left, Right, Up};
use engine::{Board, Cell, Direction, Domino, Game, MoveError, Region};

fn cell(row: u8, col: u8) -> Cell {
    Cell { row, col }
}

fn domino(a: u8, b: u8) -> Domino {
    Domino::new(a, b).unwrap()
}

fn board(cells: &[Cell]) -> Board {
    Board::new(vec![Region {
        cells: cells.to_vec(),
        rule: None,
    }])
    .unwrap()
}

fn rectangle(rows: u8, cols: u8) -> Board {
    let cells: Vec<Cell> = (0..rows)
        .flat_map(|row| (0..cols).map(move |col| cell(row, col)))
        .collect();
    board(&cells)
}

/// The cells under a domino's first and second halves.
fn spots(game: &Game, index: usize) -> Option<[Cell; 2]> {
    game.placement(index)
        .map(|placement| placement.halves().map(|(cell, _)| cell))
}

fn game(board: Board, count: u8) -> Game {
    Game::new(board, (0..count).map(|half| domino(half, 6)).collect())
}

#[test]
fn every_domino_starts_in_the_tray_facing_right() {
    let game = game(rectangle(2, 2), 2);
    assert_eq!(game.dominoes(), [domino(0, 6), domino(1, 6)]);
    assert_eq!(game.facing(0), Some(Right));
    assert_eq!(game.placement(0), None);
    assert!(game.placements().is_empty());
    assert_eq!(game.facing(2), None);
}

#[test]
fn placing_puts_the_first_half_on_the_cell_and_the_second_beside_it() {
    let mut game = game(rectangle(2, 3), 1);
    game.place(0, cell(1, 1)).unwrap();
    assert_eq!(
        game.placement(0).unwrap().halves(),
        [(cell(1, 1), 0), (cell(1, 2), 6)]
    );
    assert_eq!(game.placements(), [game.placement(0).unwrap()]);
}

#[test]
fn a_placed_domino_can_move_onto_its_own_cells() {
    let mut game = game(rectangle(1, 3), 1);
    game.place(0, cell(0, 0)).unwrap();
    game.place(0, cell(0, 1)).unwrap();
    assert_eq!(spots(&game, 0), Some([cell(0, 1), cell(0, 2)]));
}

#[test]
fn an_illegal_placement_is_refused_and_changes_nothing() {
    let mut game = game(rectangle(2, 3), 2);
    game.place(0, cell(0, 0)).unwrap();
    game.place(1, cell(1, 0)).unwrap();
    let before = game.clone();

    assert_eq!(
        game.place(1, cell(0, 1)),
        Err(MoveError::Overlap(cell(0, 1)))
    );
    assert_eq!(game.place(1, cell(1, 2)), Err(MoveError::OffBoard));
    assert_eq!(game.place(1, cell(5, 5)), Err(MoveError::OffBoard));
    assert_eq!(game.place(2, cell(0, 0)), Err(MoveError::NoSuchDomino(2)));
    assert_eq!(game, before);
}

#[test]
fn the_edge_of_the_grid_does_not_wrap() {
    let mut game = game(rectangle(1, 2), 1);
    assert_eq!(game.place(0, cell(0, 255)), Err(MoveError::OffBoard));
}

#[test]
fn removing_sends_a_domino_back_to_the_tray() {
    let mut game = game(rectangle(2, 2), 1);
    game.place(0, cell(0, 0)).unwrap();
    game.rotate(0).unwrap();
    game.remove(0).unwrap();
    assert_eq!(game.placement(0), None);
    assert_eq!(game.facing(0), Some(Down));
    assert_eq!(game.remove(0), Err(MoveError::InTray(0)));
    assert_eq!(game.remove(1), Err(MoveError::NoSuchDomino(1)));
}

#[test]
fn turning_in_the_tray_goes_clockwise() {
    let mut game = game(rectangle(1, 2), 1);
    for expected in [Down, Left, Up, Right] {
        game.rotate(0).unwrap();
        assert_eq!(game.facing(0), Some(expected));
    }
    assert_eq!(game.rotate(1), Err(MoveError::NoSuchDomino(1)));
}

#[test]
fn a_free_turn_pivots_on_the_first_half() {
    let mut game = game(rectangle(3, 3), 1);
    game.place(0, cell(1, 1)).unwrap();
    for (facing, second) in [
        (Down, cell(2, 1)),
        (Left, cell(1, 0)),
        (Up, cell(0, 1)),
        (Right, cell(1, 2)),
    ] {
        game.rotate(0).unwrap();
        assert_eq!(game.facing(0), Some(facing));
        assert_eq!(spots(&game, 0), Some([cell(1, 1), second]));
    }
}

#[test]
fn a_blocked_turn_pivots_on_the_second_half() {
    // Along the bottom row, there is nothing below the first half.
    let mut game = game(rectangle(2, 2), 1);
    game.place(0, cell(1, 0)).unwrap();
    game.rotate(0).unwrap();
    assert_eq!(game.facing(0), Some(Down));
    assert_eq!(spots(&game, 0), Some([cell(0, 1), cell(1, 1)]));
}

#[test]
fn a_domino_in_the_way_also_moves_the_pivot() {
    let mut game = game(rectangle(3, 2), 2);
    game.place(1, cell(2, 0)).unwrap();
    game.place(0, cell(1, 0)).unwrap();
    game.rotate(0).unwrap();
    assert_eq!(spots(&game, 0), Some([cell(0, 1), cell(1, 1)]));
}

#[test]
fn a_domino_with_no_room_to_turn_flips_in_place() {
    let mut game = game(rectangle(1, 2), 1);
    game.place(0, cell(0, 0)).unwrap();
    game.rotate(0).unwrap();
    assert_eq!(game.facing(0), Some(Left));
    assert_eq!(
        game.placement(0).unwrap().halves(),
        [(cell(0, 1), 0), (cell(0, 0), 6)]
    );
}
