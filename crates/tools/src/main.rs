//! Command-line helpers for world files.
//!
//! ```text
//! cargo run --release -p tools -- pick <easy|medium|hard> [--seeds N] [--show N] [--outline FILE]
//! cargo run --release -p tools -- review <world.json>
//! ```
//!
//! `pick` builds fog boards from seeds 0 up, ranks them from easiest to
//! hardest, and prints an even spread of them. `review` prints every board in a
//! world file.

use std::collections::BTreeMap;
use std::process::ExitCode;

use engine::{
    Cell, Difficulty, FogBoard, GENERATOR_VERSION, Outline, Rule, World, generate, generate_in,
};

const USAGE: &str = "usage:
  tools pick <easy|medium|hard> [--seeds N] [--show N] [--outline FILE]
  tools review <world.json>";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match run(&args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("{message}");
            ExitCode::FAILURE
        }
    }
}

fn run(args: &[String]) -> Result<(), String> {
    match args {
        [command, difficulty, options @ ..] if command == "pick" => {
            pick(&Pick::parse(difficulty, options)?)
        }
        [command, path] if command == "review" => review(path),
        _ => Err(USAGE.into()),
    }
}

#[derive(Debug, PartialEq)]
struct Pick {
    difficulty: Difficulty,
    seeds: u64,
    show: usize,
    outline: Option<String>,
}

impl Pick {
    fn parse(difficulty: &str, options: &[String]) -> Result<Pick, String> {
        let difficulty = match difficulty {
            "easy" => Difficulty::Easy,
            "medium" => Difficulty::Medium,
            "hard" => Difficulty::Hard,
            _ => return Err(USAGE.into()),
        };
        let mut pick = Pick {
            difficulty,
            seeds: 100,
            show: 5,
            outline: None,
        };
        let mut options = options.iter();
        while let Some(option) = options.next() {
            let value = options.next().ok_or(USAGE)?;
            let number = || value.parse().map_err(|_| USAGE.to_string());
            match option.as_str() {
                "--seeds" => pick.seeds = number()?,
                "--show" => pick.show = number()? as usize,
                "--outline" => pick.outline = Some(value.clone()),
                _ => return Err(USAGE.into()),
            }
        }
        Ok(pick)
    }
}

fn pick(pick: &Pick) -> Result<(), String> {
    let outline = match &pick.outline {
        Some(path) => {
            let drawing = std::fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))?;
            Some(Outline::parse(&drawing).map_err(|e| format!("{path}: {e}"))?)
        }
        None => None,
    };
    let mut candidates: Vec<FogBoard> = (0..pick.seeds)
        .filter_map(|seed| {
            match &outline {
                Some(outline) => generate_in(outline, seed, pick.difficulty, GENERATOR_VERSION),
                None => generate(seed, pick.difficulty, GENERATOR_VERSION),
            }
            .ok()
        })
        .filter_map(FogBoard::new)
        .collect();
    candidates.sort_by_key(|board| (board.rating(), board.puzzle.seed));
    println!(
        "{} fog boards from {} seeds, generator version {GENERATOR_VERSION}, easiest first",
        candidates.len(),
        pick.seeds
    );
    for index in spread(candidates.len(), pick.show) {
        println!("\nrank {} of {}", index + 1, candidates.len());
        print!("{}", describe(&candidates[index]));
    }
    Ok(())
}

/// Up to `show` indexes into `len` items, evenly spread, both ends included.
fn spread(len: usize, show: usize) -> Vec<usize> {
    let show = show.min(len);
    (0..show)
        .map(|i| {
            if show == 1 {
                0
            } else {
                i * (len - 1) / (show - 1)
            }
        })
        .collect()
}

fn review(path: &str) -> Result<(), String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))?;
    let world = World::from_json(&text).map_err(|e| e.to_string())?;
    println!("{}", world.name);
    for entry in world.all() {
        println!("\n{}", entry.id);
        print!("{}", describe(&entry.build().map_err(|e| e.to_string())?));
    }
    Ok(())
}

/// A fog board as text: a letter for each region, then the rules, where `*`
/// marks one that shows from the start.
fn describe(built: &FogBoard) -> String {
    let puzzle = &built.puzzle;
    let rating = built.rating();
    let mut text = format!(
        "seed {} ({:?}): hardest step {:?}, effort {}, {} dominoes\n",
        puzzle.seed, puzzle.difficulty, rating.hardest, rating.effort, rating.dominoes
    );

    let regions = puzzle.board.regions();
    let names: Vec<char> = ('A'..='Z').chain('a'..='z').collect();
    let name = |region: usize| names.get(region).copied().unwrap_or('?');
    let mut letters = BTreeMap::new();
    for (index, region) in regions.iter().enumerate() {
        for &cell in &region.cells {
            letters.insert(cell, name(index));
        }
    }
    let rows = letters.keys().map(|cell| cell.row).max().unwrap_or(0);
    let cols = letters.keys().map(|cell| cell.col).max().unwrap_or(0);
    for row in 0..=rows {
        let line: String = (0..=cols)
            .map(|col| letters.get(&Cell { row, col }).copied().unwrap_or('.'))
            .collect();
        text += &format!("  {line}\n");
    }

    let rules: Vec<String> = regions
        .iter()
        .enumerate()
        .filter_map(|(index, region)| {
            let rule = match region.rule? {
                Rule::Sum(n) => format!("={n}"),
                Rule::GreaterThan(n) => format!(">{n}"),
                Rule::LessThan(n) => format!("<{n}"),
                Rule::AllEqual => "same".into(),
                Rule::AllDifferent => "different".into(),
                Rule::Near(n) => format!("{n}±1"),
            };
            let lit = if built.fog.is_lit(index) { "*" } else { "" };
            Some(format!("{}{lit} {rule}", name(index)))
        })
        .collect();
    text += &format!("  rules: {}\n", rules.join(", "));

    let dominoes: Vec<String> = puzzle
        .dominoes
        .iter()
        .map(|domino| format!("{}{}", domino.first(), domino.second()))
        .collect();
    text += &format!("  tray: {}\n", dominoes.join(" "));
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(text: &str) -> Vec<String> {
        text.split_whitespace().map(String::from).collect()
    }

    #[test]
    fn pick_reads_its_options() {
        let pick = Pick::parse("hard", &words("--seeds 7 --show 2 --outline o.txt")).unwrap();
        assert_eq!(
            pick,
            Pick {
                difficulty: Difficulty::Hard,
                seeds: 7,
                show: 2,
                outline: Some("o.txt".into()),
            }
        );
        assert!(Pick::parse("harder", &[]).is_err());
        assert!(Pick::parse("easy", &words("--seeds")).is_err());
        assert!(Pick::parse("easy", &words("--seeds many")).is_err());
    }

    #[test]
    fn the_spread_includes_the_easiest_and_hardest() {
        assert_eq!(spread(10, 4), [0, 3, 6, 9]);
        assert_eq!(spread(3, 5), [0, 1, 2]);
        assert_eq!(spread(5, 1), [0]);
        assert!(spread(0, 5).is_empty());
    }

    #[test]
    fn a_described_board_marks_the_rules_that_show() {
        let puzzle = generate(3, Difficulty::Easy, GENERATOR_VERSION).unwrap();
        let built = FogBoard::new(puzzle).unwrap();
        let text = describe(&built);
        assert!(text.starts_with("seed 3 (Easy)"), "{text}");
        assert_eq!(text.matches('*').count(), built.fog.lit().count());
    }
}
