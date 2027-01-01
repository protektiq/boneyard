//! What the board looks like: tag text, region colors, outlines, and pips.
//! Nothing here decides a game rule.

use engine::{Board, Cell, Region, RegionStatus, Rule};

/// How many region colors the stylesheet defines, as `.tone-0` onward.
pub const TONES: usize = 7;

/// The short text on a region's tag.
pub fn tag_text(rule: Rule) -> String {
    match rule {
        Rule::Sum(target) => target.to_string(),
        Rule::GreaterThan(target) => format!(">{target}"),
        Rule::LessThan(target) => format!("<{target}"),
        Rule::AllEqual => "=".to_string(),
        Rule::AllDifferent => "≠".to_string(),
        Rule::Near(target) => format!("{target}±1"),
    }
}

/// A region's rule and cells in words, for screen readers.
pub fn tag_label(rule: Rule, region: &Region) -> String {
    let rule = match rule {
        Rule::Sum(target) => format!("Adds up to {target}"),
        Rule::GreaterThan(target) => format!("Adds up to more than {target}"),
        Rule::LessThan(target) => format!("Adds up to less than {target}"),
        Rule::AllEqual => "Every half matches".to_string(),
        Rule::AllDifferent => "Every half differs".to_string(),
        Rule::Near(target) => format!("Adds up to {target}, give or take 1"),
    };
    format!("{rule}: {}", cell_list(region))
}

/// What a tag's label adds once its region is full.
pub fn status_words(status: RegionStatus) -> &'static str {
    match status {
        RegionStatus::Open => "",
        RegionStatus::Met => ", met",
        RegionStatus::Broken => ", broken",
    }
}

/// A color for each region, different from its neighbors' colors while there
/// are enough to go round. Rules play no part, so a color says nothing about a
/// rule that is still fogged.
pub fn tones(board: &Board) -> Vec<usize> {
    let touch = |a: &Region, b: &Region| {
        a.cells
            .iter()
            .any(|&cell| b.cells.iter().any(|&other| cell.is_beside(other)))
    };
    let regions = board.regions();
    let mut tones: Vec<usize> = Vec::with_capacity(regions.len());
    for (index, region) in regions.iter().enumerate() {
        let taken: Vec<usize> = regions[..index]
            .iter()
            .zip(&tones)
            .filter(|(other, _)| touch(region, other))
            .map(|(_, &tone)| tone)
            .collect();
        // Starting at a different color each time spreads them out.
        let tone = (0..TONES)
            .map(|step| (index + step) % TONES)
            .find(|tone| !taken.contains(tone))
            .unwrap_or(index % TONES);
        tones.push(tone);
    }
    tones
}

/// What a screen reader is told about a region whose rule is fogged.
pub fn fog_label(region: &Region) -> String {
    format!("Hidden rule: {}", cell_list(region))
}

fn cell_list(region: &Region) -> String {
    let cells: Vec<String> = region
        .cells
        .iter()
        .map(|cell| format!("row {} column {}", cell.row + 1, cell.col + 1))
        .collect();
    cells.join(", ")
}

/// The sides of a region's cells that do not join another of its cells, as
/// lines from `(x1, y1)` to `(x2, y2)` in units of one cell.
pub fn outline(region: &Region) -> Vec<[u16; 4]> {
    let mut lines = Vec::new();
    for &Cell { row, col } in &region.cells {
        let joined = |rows: i16, cols: i16| {
            region.cells.iter().any(|other| {
                i16::from(other.row) == i16::from(row) + rows
                    && i16::from(other.col) == i16::from(col) + cols
            })
        };
        let (x, y) = (u16::from(col), u16::from(row));
        for (inside, line) in [
            (joined(-1, 0), [x, y, x + 1, y]),
            (joined(0, 1), [x + 1, y, x + 1, y + 1]),
            (joined(1, 0), [x, y + 1, x + 1, y + 1]),
            (joined(0, -1), [x, y, x, y + 1]),
        ] {
            if !inside {
                lines.push(line);
            }
        }
    }
    lines
}

/// Where the pips of a half sit, on a three by three grid numbered in reading
/// order.
pub fn pips(value: u8) -> &'static [u8] {
    match value {
        1 => &[4],
        2 => &[2, 6],
        3 => &[2, 4, 6],
        4 => &[0, 2, 6, 8],
        5 => &[0, 2, 4, 6, 8],
        6 => &[0, 2, 3, 5, 6, 8],
        _ => &[],
    }
}

#[cfg(test)]
mod tests {
    use engine::{Difficulty, GENERATOR_VERSION, generate};

    use super::*;

    fn region(cells: &[(u8, u8)], rule: Option<Rule>) -> Region {
        let cells = cells.iter().map(|&(row, col)| Cell { row, col }).collect();
        Region { cells, rule }
    }

    #[test]
    fn tags_are_short() {
        let text = [
            Rule::Sum(7),
            Rule::GreaterThan(7),
            Rule::LessThan(7),
            Rule::AllEqual,
            Rule::AllDifferent,
            Rule::Near(7),
        ]
        .map(tag_text);
        assert_eq!(text, ["7", ">7", "<7", "=", "≠", "7±1"]);
    }

    #[test]
    fn a_label_names_the_rule_and_the_cells() {
        let region = region(&[(0, 0), (0, 1)], Some(Rule::Sum(7)));
        assert_eq!(
            tag_label(Rule::Sum(7), &region),
            "Adds up to 7: row 1 column 1, row 1 column 2"
        );
    }

    #[test]
    fn touching_regions_get_different_colors() {
        for difficulty in [Difficulty::Easy, Difficulty::Medium, Difficulty::Hard] {
            for seed in 0..20 {
                let puzzle = generate(seed, difficulty, GENERATOR_VERSION).expect("a board");
                let regions = puzzle.board.regions();
                let tones = tones(&puzzle.board);
                assert_eq!(tones.len(), regions.len());
                for (i, a) in regions.iter().enumerate() {
                    for (j, b) in regions.iter().enumerate().skip(i + 1) {
                        let beside = a
                            .cells
                            .iter()
                            .any(|&x| b.cells.iter().any(|&y| x.is_beside(y)));
                        if beside {
                            assert_ne!(tones[i], tones[j], "{difficulty:?} seed {seed}");
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn an_outline_leaves_out_the_sides_between_a_regions_cells() {
        let lines = outline(&region(&[(0, 0), (0, 1)], None));
        assert_eq!(lines.len(), 6);
        assert!(!lines.contains(&[1, 0, 1, 1]));
    }

    #[test]
    fn a_half_has_as_many_pips_as_its_value() {
        for value in 0..=6 {
            assert_eq!(pips(value).len(), usize::from(value));
        }
    }
}
