//! Shaped boards: an outline drawn in text, checked for a tiling, then filled.

use std::collections::BTreeSet;

use engine::{
    Cell, Difficulty, GENERATOR_VERSION, GenerateError, Outline, OutlineError, Puzzle,
    RegionStatus, generate_in,
};

/// A hull, a deck, and a sail: 26 cells.
const SHIP: &str = "
    ....##....
    ....####..
    ....##....
    ##########
    .########.
";

const LEVELS: [Difficulty; 3] = [Difficulty::Easy, Difficulty::Medium, Difficulty::Hard];

fn outline(drawing: &str) -> Outline {
    Outline::parse(drawing).unwrap()
}

fn make(outline: &Outline, seed: u64, difficulty: Difficulty) -> Puzzle {
    generate_in(outline, seed, difficulty, GENERATOR_VERSION).unwrap()
}

#[test]
fn a_ship_outline_produces_boards_that_fill_it() {
    let ship = outline(SHIP);
    assert_eq!(ship.cells().len(), 26);
    let wanted: BTreeSet<Cell> = ship.cells().iter().copied().collect();
    for difficulty in LEVELS {
        for seed in 0..20 {
            let puzzle = make(&ship, seed, difficulty);
            let context = format!("{difficulty:?} seed {seed}");

            let cells: BTreeSet<Cell> = puzzle
                .board
                .regions()
                .iter()
                .flat_map(|region| region.cells.iter().copied())
                .collect();
            assert_eq!(cells, wanted, "{context}");
            assert_eq!(puzzle.dominoes.len(), 13, "{context}");

            let statuses = puzzle.board.check(&puzzle.solution).expect(&context);
            assert!(
                statuses.iter().all(|&s| s == RegionStatus::Met),
                "{context}"
            );
            let grid = puzzle.solution.iter().flat_map(|p| p.halves()).collect();
            assert_eq!(puzzle.board.solve(&puzzle.dominoes, 2), [grid], "{context}");

            let (needed, allowed) = difficulty.steps();
            let deduction = puzzle.board.deduce(&puzzle.dominoes, allowed);
            assert!(deduction.solved, "{context}");
            assert!(deduction.hardest() >= Some(needed), "{context}");
        }
    }
}

#[test]
fn the_same_seed_gives_the_same_shaped_board_and_others_differ() {
    let ship = outline(SHIP);
    assert_eq!(
        make(&ship, 9, Difficulty::Medium),
        make(&ship, 9, Difficulty::Medium)
    );
    assert_ne!(
        make(&ship, 9, Difficulty::Medium).solution,
        make(&ship, 10, Difficulty::Medium).solution
    );
}

#[test]
fn the_outline_is_moved_to_the_top_left() {
    let cell = |row, col| Cell { row, col };
    assert_eq!(
        outline("\n\n  ...##\n  ....#\n  ....#\n").cells(),
        [cell(0, 0), cell(0, 1), cell(1, 1), cell(2, 1)]
    );
}

#[test]
fn an_even_outline_that_cannot_be_tiled_is_a_clear_error() {
    // Both colors of the checkerboard have four cells here, so only matching
    // shows that the two arms on the left want the same neighbor.
    let drawing = ".#...\n###..\n..###\n...#.";
    let error = Outline::parse(drawing).unwrap_err();
    assert!(
        matches!(
            error,
            OutlineError::NoTiling {
                cells: 8,
                fit: 3,
                ..
            }
        ),
        "{error:?}"
    );
    let message = error.to_string();
    assert!(message.contains("dominoes cannot cover"), "{message}");
    assert!(message.contains("line "), "{message}");

    // Two cells apart, and four in a T.
    for drawing in ["#..#", ".#.\n###"] {
        assert!(matches!(
            Outline::parse(drawing),
            Err(OutlineError::NoTiling { .. })
        ));
    }
}

#[test]
fn the_uncovered_cell_is_named_where_it_was_drawn() {
    // Lines and columns count from 1 in the text as given.
    assert_eq!(
        Outline::parse("\n  ##.#..#"),
        Err(OutlineError::NoTiling {
            cells: 4,
            fit: 1,
            line: 2,
            column: 6,
        })
    );
}

#[test]
fn other_bad_outlines_are_errors() {
    assert_eq!(Outline::parse(""), Err(OutlineError::Empty));
    assert_eq!(Outline::parse(" ..\n.. "), Err(OutlineError::Empty));
    assert_eq!(Outline::parse("###"), Err(OutlineError::Odd { cells: 3 }));
    assert_eq!(
        Outline::parse("##\n#x"),
        Err(OutlineError::UnknownMark {
            mark: 'x',
            line: 2,
            column: 2
        })
    );
    // A double-six set has 28 dominoes.
    assert!(Outline::parse(&"#".repeat(56)).is_ok());
    assert_eq!(
        Outline::parse(&"#".repeat(58)),
        Err(OutlineError::TooManyCells { cells: 58 })
    );
    let apart = format!("##{}##", ".".repeat(300));
    assert_eq!(Outline::parse(&apart), Err(OutlineError::TooSpreadOut));
    let apart = format!("##{}##", "\n".repeat(300));
    assert_eq!(Outline::parse(&apart), Err(OutlineError::TooSpreadOut));
}

#[test]
fn an_outline_too_small_for_the_difficulty_gives_up() {
    // One domino never needs a contradiction step.
    let result = generate_in(&outline("##"), 1, Difficulty::Hard, GENERATOR_VERSION);
    assert!(
        matches!(result, Err(GenerateError::NoBoard { .. })),
        "{result:?}"
    );
}

#[test]
fn shaped_boards_start_at_generator_version_2() {
    let ship = outline(SHIP);
    for version in [0, 1, GENERATOR_VERSION + 1] {
        assert_eq!(
            generate_in(&ship, 1, Difficulty::Easy, version),
            Err(GenerateError::Version(version))
        );
    }
}
