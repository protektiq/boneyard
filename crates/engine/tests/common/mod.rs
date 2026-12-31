//! Hand-made boards, written as text.

use std::collections::BTreeMap;

use engine::{Board, Cell, Domino, Region, Rule, ValueGrid};

/// Draws a board from text. A letter names a cell's region and `.` is a hole.
/// A region with no entry in `rules` has no rule.
pub fn board(rows: &[&str], rules: &[(char, Rule)]) -> Board {
    let mut regions: BTreeMap<char, Vec<Cell>> = BTreeMap::new();
    for (row, line) in (0u8..).zip(rows) {
        for (col, name) in (0u8..).zip(line.chars()) {
            if name != '.' {
                regions.entry(name).or_default().push(Cell { row, col });
            }
        }
    }
    let regions = regions
        .into_iter()
        .map(|(name, cells)| Region {
            cells,
            rule: rules.iter().find(|(n, _)| *n == name).map(|&(_, r)| r),
        })
        .collect();
    Board::new(regions).unwrap()
}

/// Dominoes written as pairs of digits, such as `"16 44"`.
pub fn tray(text: &str) -> Vec<Domino> {
    text.split_whitespace()
        .map(|pair| {
            let halves: Vec<u8> = pair.bytes().map(|byte| byte - b'0').collect();
            Domino::new(halves[0], halves[1]).unwrap()
        })
        .collect()
}

/// A value grid written the same way as its board.
pub fn grid(rows: &[&str]) -> ValueGrid {
    let mut grid = ValueGrid::new();
    for (row, line) in (0u8..).zip(rows) {
        for (col, value) in (0u8..).zip(line.chars()) {
            if let Some(value) = value.to_digit(10) {
                grid.insert(Cell { row, col }, value as u8);
            }
        }
    }
    grid
}
