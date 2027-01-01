//! Same seed, same board, on every machine. The stored results must match
//! natively and in WebAssembly:
//!
//! ```sh
//! cargo test -p engine --test seeds
//! cargo test -p engine --test seeds --target wasm32-unknown-unknown
//! ```
//!
//! A change that alters any stored board needs a new generator version.

use std::fmt::Write;

use engine::{
    Difficulty, GENERATOR_VERSION, Outline, Puzzle, RUN_BOARDS, Rule, generate, generate_in,
    power_offer, run_boards,
};

#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test;

const STORED: [(u32, &str); 2] = [
    (1, include_str!("data/seeds_v1.txt")),
    (2, include_str!("data/seeds_v2.txt")),
];

/// Boards inside [`SHIP`], which versions before 2 could not make.
const STORED_SHAPED: [(u32, &str); 1] = [(2, include_str!("data/seeds_shaped_v2.txt"))];

/// The regions each board's fog leaves lit.
const STORED_FOG: [(u32, &str); 1] = [(2, include_str!("data/seeds_fog_v2.txt"))];

/// Every board of a few runs.
const STORED_RUN: [(u32, &str); 1] = [(2, include_str!("data/seeds_run_v2.txt"))];

/// The powers offered after each board of the same runs.
const STORED_OFFERS: &str = include_str!("data/seeds_offers_v2.txt");

/// Seed 26 is one whose boss needs a second seed.
const RUN_SEEDS: [u64; 7] = [
    0,
    1,
    26,
    42,
    u32::MAX as u64 + 1,
    0x0123_4567_89ab_cdef,
    u64::MAX,
];

const SHIP: &str = "
    ....##....
    ....####..
    ....##....
    ##########
    .########.
";

/// Twenty seeds, including some that do not fit in 32 bits.
const SEEDS: [u64; 20] = [
    0,
    1,
    2,
    3,
    4,
    5,
    6,
    7,
    42,
    100,
    1_000,
    65_535,
    1_000_000,
    2_026_123_100,
    u32::MAX as u64,
    u32::MAX as u64 + 1,
    0x0123_4567_89ab_cdef,
    0x8000_0000_0000_0000,
    u64::MAX - 1,
    u64::MAX,
];

/// A puzzle on one line: the tray, each region with its rule, and the solution.
fn describe(puzzle: &Puzzle) -> String {
    let mut line = format!("{:?} {} |", puzzle.difficulty, puzzle.seed);
    for domino in &puzzle.dominoes {
        write!(line, " {}{}", domino.first(), domino.second()).unwrap();
    }
    line.push_str(" |");
    for region in puzzle.board.regions() {
        line.push(' ');
        for cell in &region.cells {
            write!(line, "{}{}", cell.row, cell.col).unwrap();
            line.push('.');
        }
        match region.rule {
            None => line.push('-'),
            Some(Rule::Sum(n)) => write!(line, "{n}").unwrap(),
            Some(Rule::GreaterThan(n)) => write!(line, ">{n}").unwrap(),
            Some(Rule::LessThan(n)) => write!(line, "<{n}").unwrap(),
            Some(Rule::AllEqual) => line.push('='),
            Some(Rule::AllDifferent) => line.push('!'),
            Some(Rule::Near(n)) => write!(line, "~{n}").unwrap(),
        }
    }
    line.push_str(" |");
    for placement in &puzzle.solution {
        line.push(' ');
        for (cell, value) in placement.halves() {
            write!(line, "{}{}{value}", cell.row, cell.col).unwrap();
        }
    }
    line
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test)]
fn stored_seeds_still_give_the_same_boards() {
    assert_eq!(STORED.last().map(|s| s.0), Some(GENERATOR_VERSION));
    for (version, stored) in STORED {
        let mut stored = stored.lines();
        for difficulty in [Difficulty::Easy, Difficulty::Medium, Difficulty::Hard] {
            for seed in SEEDS {
                let puzzle = generate(seed, difficulty, version).unwrap();
                assert_eq!(Some(describe(&puzzle).as_str()), stored.next());
            }
        }
        assert_eq!(stored.next(), None);
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test)]
fn stored_seeds_still_give_the_same_shaped_boards() {
    assert_eq!(STORED_SHAPED.last().map(|s| s.0), Some(GENERATOR_VERSION));
    let ship = Outline::parse(SHIP).unwrap();
    for (version, stored) in STORED_SHAPED {
        let mut stored = stored.lines();
        for difficulty in [Difficulty::Easy, Difficulty::Medium, Difficulty::Hard] {
            for seed in SEEDS {
                let puzzle = generate_in(&ship, seed, difficulty, version).unwrap();
                assert_eq!(Some(describe(&puzzle).as_str()), stored.next());
            }
        }
        assert_eq!(stored.next(), None);
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test)]
fn stored_seeds_still_give_the_same_fog() {
    assert_eq!(STORED_FOG.last().map(|s| s.0), Some(GENERATOR_VERSION));
    for (version, stored) in STORED_FOG {
        let mut stored = stored.lines();
        for difficulty in [Difficulty::Easy, Difficulty::Medium, Difficulty::Hard] {
            for seed in SEEDS {
                let fog = generate(seed, difficulty, version).unwrap().fog().unwrap();
                let mut line = format!("{difficulty:?} {seed} |");
                for region in fog.lit() {
                    write!(line, " {region}").unwrap();
                }
                assert_eq!(Some(line.as_str()), stored.next());
            }
        }
        assert_eq!(stored.next(), None);
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test)]
fn stored_seeds_still_give_the_same_runs() {
    assert_eq!(STORED_RUN.last().map(|s| s.0), Some(GENERATOR_VERSION));
    for (version, stored) in STORED_RUN {
        let mut stored = stored.lines();
        for seed in RUN_SEEDS {
            for board in run_boards(seed, version).unwrap() {
                let built = board.build().unwrap();
                let mut line = format!("{seed} | {} |", describe(&built.puzzle));
                for region in built.fog.iter().flat_map(|fog| fog.lit()) {
                    write!(line, " {region}").unwrap();
                }
                assert_eq!(Some(line.as_str()), stored.next());
            }
        }
        assert_eq!(stored.next(), None);
    }
}

#[cfg_attr(not(target_arch = "wasm32"), test)]
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test)]
fn stored_seeds_still_give_the_same_offers() {
    let mut stored = STORED_OFFERS.lines();
    for seed in RUN_SEEDS {
        let mut line = format!("{seed} |");
        for number in 1..RUN_BOARDS {
            write!(line, " {:?}", power_offer(seed, number)).unwrap();
        }
        assert_eq!(Some(line.as_str()), stored.next());
    }
    assert_eq!(stored.next(), None);
}
