use RegionStatus::{Broken, Met, Open};
use engine::{
    Board, BoardError, Cell, CheckError, Domino, DominoError, Placement, PlacementError, Region,
    RegionStatus, Rule,
};

fn cell(row: u8, col: u8) -> Cell {
    Cell { row, col }
}

fn lay(a: u8, b: u8, first: Cell, second: Cell) -> Placement {
    Placement::new(Domino::new(a, b).unwrap(), first, second).unwrap()
}

fn region(cells: &[Cell], rule: Option<Rule>) -> Region {
    Region {
        cells: cells.to_vec(),
        rule,
    }
}

/// The status of a two-cell region covered by one domino showing `a` and `b`.
fn pair(rule: Option<Rule>, a: u8, b: u8) -> RegionStatus {
    let cells = [cell(0, 0), cell(0, 1)];
    let board = Board::new(vec![region(&cells, rule)]).unwrap();
    board.check(&[lay(a, b, cells[0], cells[1])]).unwrap()[0]
}

#[test]
fn sum_is_met_only_by_the_exact_total() {
    assert_eq!(pair(Some(Rule::Sum(7)), 3, 4), Met);
    assert_eq!(pair(Some(Rule::Sum(7)), 3, 3), Broken);
    assert_eq!(pair(Some(Rule::Sum(7)), 4, 4), Broken);
}

#[test]
fn greater_than_excludes_the_target() {
    assert_eq!(pair(Some(Rule::GreaterThan(7)), 4, 4), Met);
    assert_eq!(pair(Some(Rule::GreaterThan(7)), 3, 4), Broken);
    assert_eq!(pair(Some(Rule::GreaterThan(7)), 1, 2), Broken);
}

#[test]
fn less_than_excludes_the_target() {
    assert_eq!(pair(Some(Rule::LessThan(7)), 3, 3), Met);
    assert_eq!(pair(Some(Rule::LessThan(7)), 3, 4), Broken);
    assert_eq!(pair(Some(Rule::LessThan(7)), 6, 6), Broken);
}

#[test]
fn near_allows_one_either_way() {
    assert_eq!(pair(Some(Rule::Near(7)), 3, 3), Met);
    assert_eq!(pair(Some(Rule::Near(7)), 3, 4), Met);
    assert_eq!(pair(Some(Rule::Near(7)), 4, 4), Met);
    assert_eq!(pair(Some(Rule::Near(7)), 2, 3), Broken);
    assert_eq!(pair(Some(Rule::Near(7)), 4, 5), Broken);
    assert_eq!(pair(Some(Rule::Near(0)), 0, 1), Met);
}

#[test]
fn all_equal_needs_matching_values() {
    assert_eq!(pair(Some(Rule::AllEqual), 5, 5), Met);
    assert_eq!(pair(Some(Rule::AllEqual), 5, 4), Broken);
}

#[test]
fn all_different_needs_distinct_values() {
    assert_eq!(pair(Some(Rule::AllDifferent), 0, 6), Met);
    assert_eq!(pair(Some(Rule::AllDifferent), 2, 2), Broken);
}

#[test]
fn a_region_without_a_rule_is_met_once_full() {
    assert_eq!(pair(None, 2, 5), Met);
}

#[test]
fn an_empty_or_partly_filled_region_is_open() {
    // A three-cell region: one domino covers only two of its cells.
    let cells = [cell(0, 0), cell(0, 1), cell(0, 2)];
    let rules = [
        None,
        Some(Rule::Sum(1)),
        Some(Rule::GreaterThan(17)),
        Some(Rule::LessThan(1)),
        Some(Rule::AllEqual),
        Some(Rule::AllDifferent),
    ];
    for rule in rules {
        let board = Board::new(vec![region(&cells, rule)]).unwrap();
        assert_eq!(board.check(&[]).unwrap(), [Open], "{rule:?}");
        // These values already rule out most targets, but the region is not full.
        let partly = [lay(6, 6, cells[0], cells[1])];
        assert_eq!(board.check(&partly).unwrap(), [Open], "{rule:?}");
    }
}

#[test]
fn each_region_is_reported_in_board_order() {
    // Two vertical dominoes, each split across two regions.
    let board = Board::new(vec![
        region(&[cell(0, 0), cell(0, 1)], Some(Rule::AllEqual)),
        region(&[cell(1, 0)], Some(Rule::Sum(2))),
        region(&[cell(1, 1), cell(1, 2)], None),
    ])
    .unwrap();
    let placements = [
        lay(3, 2, cell(0, 0), cell(1, 0)),
        lay(4, 0, cell(0, 1), cell(1, 1)),
    ];
    assert_eq!(board.check(&placements).unwrap(), [Broken, Met, Open]);
}

#[test]
fn the_first_half_lands_on_the_first_cell() {
    let board = Board::new(vec![
        region(&[cell(0, 0)], Some(Rule::Sum(1))),
        region(&[cell(0, 1)], Some(Rule::Sum(6))),
    ])
    .unwrap();
    let forward = [lay(1, 6, cell(0, 0), cell(0, 1))];
    let reversed = [lay(1, 6, cell(0, 1), cell(0, 0))];
    assert_eq!(board.check(&forward).unwrap(), [Met, Met]);
    assert_eq!(board.check(&reversed).unwrap(), [Broken, Broken]);
}

#[test]
fn placements_off_the_board_or_overlapping_are_refused() {
    let cells = [cell(0, 0), cell(0, 1), cell(0, 2)];
    let board = Board::new(vec![region(&cells, None)]).unwrap();
    assert_eq!(
        board.check(&[lay(1, 2, cell(0, 2), cell(0, 3))]),
        Err(CheckError::OffBoard(cell(0, 3)))
    );
    assert_eq!(
        board.check(&[lay(1, 2, cells[0], cells[1]), lay(3, 4, cells[1], cells[2])]),
        Err(CheckError::Overlap(cells[1]))
    );
}

#[test]
fn a_domino_half_is_at_most_six() {
    assert!(Domino::new(0, 6).is_ok());
    assert_eq!(Domino::new(7, 0), Err(DominoError(7)));
    assert_eq!(Domino::new(0, 255), Err(DominoError(255)));
}

#[test]
fn a_placement_needs_two_cells_that_share_an_edge() {
    let domino = Domino::new(1, 2).unwrap();
    let origin = cell(1, 1);
    for other in [cell(0, 1), cell(2, 1), cell(1, 0), cell(1, 2)] {
        assert!(Placement::new(domino, origin, other).is_ok());
    }
    for other in [origin, cell(0, 0), cell(2, 2), cell(1, 3), cell(255, 1)] {
        assert_eq!(
            Placement::new(domino, origin, other),
            Err(PlacementError {
                first: origin,
                second: other
            })
        );
    }
}

#[test]
fn a_board_rejects_bad_regions() {
    assert_eq!(Board::new(vec![]), Err(BoardError::NoRegions));
    assert_eq!(
        Board::new(vec![region(&[], None)]),
        Err(BoardError::EmptyRegion)
    );
    assert_eq!(
        Board::new(vec![region(&[cell(0, 0), cell(0, 0)], None)]),
        Err(BoardError::RepeatedCell(cell(0, 0)))
    );
    assert_eq!(
        Board::new(vec![
            region(&[cell(0, 0)], None),
            region(&[cell(0, 0)], None)
        ]),
        Err(BoardError::RepeatedCell(cell(0, 0)))
    );
}
