//! A hint in words, and the cells it is about. The engine chooses the hint;
//! nothing here decides a game rule.

use engine::{Cell, Conclusion, Domino, Game, Hint, Placement, Rule, Step, Technique};

/// How many sentences a hint has.
pub fn length(hint: &Hint) -> usize {
    match hint {
        Hint::Deduce(steps) => steps.len(),
        _ => 1,
    }
}

/// The sentence at `at`, which is less than [`length`].
pub fn sentence(hint: &Hint, at: usize, game: &Game) -> String {
    match hint {
        Hint::Lift(index) => {
            let Some(placement) = game.placement(*index) else {
                return String::new();
            };
            let [(a, _), (b, _)] = placement.halves();
            format!(
                "Mistake: the {} domino on {} and {} cannot stay there. Lift it.",
                name(placement.domino()),
                place(a),
                place(b),
            )
        }
        Hint::SwapBack(index) => match game.dominoes().get(*index) {
            Some(&domino) => format!(
                "Mistake: with the swapped {} domino there is no way to solve this board. \
                 Turn it back.",
                name(domino)
            ),
            None => String::new(),
        },
        Hint::Try(placement) => format!(
            "This board has more than one answer left, so logic cannot choose. One answer: {}.",
            put(*placement)
        ),
        Hint::Deduce(steps) => steps
            .get(at)
            .map(|&step| explain(step, step.region.and_then(|r| game.visible_rule(r))))
            .unwrap_or_default(),
    }
}

/// One step as a sentence, with the rule it reads, if it reads one.
fn explain(step: Step, rule: Option<Rule>) -> String {
    let region = match rule {
        Some(rule) => format!("the region that {}", needs(rule)),
        None => "this region".to_string(),
    };
    match step.conclusion {
        Conclusion::Place(placement) => {
            let reason = match step.technique {
                Technique::OnlySpot => {
                    format!("The {} fits in only one place", name(placement.domino()))
                }
                _ => "Only one domino can fill this spot".to_string(),
            };
            format!("{reason}, so {}.", put(placement))
        }
        Conclusion::Separate(a, b) => {
            let across = format!("{} and {}", place(a), place(b));
            match step.technique {
                Technique::NoRoom => format!(
                    "A domino across {across} would cut off an odd number of cells, \
                     so none goes there."
                ),
                _ => format!(
                    "A cell next to these has only one partner left, \
                     so no domino covers both {across}."
                ),
            }
        }
        Conclusion::RuleOut { cell, values } => {
            let because = match step.technique {
                Technique::TrayCount => {
                    format!("the halves left in the tray cannot complete {region} with it")
                }
                _ => format!("{region} could not be met with it"),
            };
            format!(
                "The half on {} cannot be {}, as {because}.",
                place(cell),
                any_of(values)
            )
        }
        Conclusion::Together(domino, a, b) => format!(
            "The {} has only one place left: {} and {}, one way round or the other.",
            name(domino),
            place(a),
            place(b),
        ),
        Conclusion::Not(placement) => {
            let [(a, x), (b, y)] = placement.halves();
            format!(
                "Suppose the {} went with the {x} on {} and the {y} on {}. That leads to a \
                 dead end, so it does not go there that way round.",
                name(placement.domino()),
                place(a),
                place(b),
            )
        }
    }
}

/// The cells the sentence at `at` speaks of.
pub fn cells(hint: &Hint, at: usize, game: &Game) -> Vec<Cell> {
    let both = |placement: Placement| placement.halves().map(|(cell, _)| cell).to_vec();
    match hint {
        Hint::Lift(index) => game.placement(*index).map(both).unwrap_or_default(),
        Hint::SwapBack(_) => Vec::new(),
        Hint::Try(placement) => both(*placement),
        Hint::Deduce(steps) => match steps.get(at).map(|step| step.conclusion) {
            Some(Conclusion::Place(p) | Conclusion::Not(p)) => both(p),
            Some(Conclusion::Separate(a, b) | Conclusion::Together(_, a, b)) => vec![a, b],
            Some(Conclusion::RuleOut { cell, .. }) => vec![cell],
            None => Vec::new(),
        },
    }
}

/// The region whose rule the sentence at `at` reads.
pub fn region(hint: &Hint, at: usize) -> Option<usize> {
    match hint {
        Hint::Deduce(steps) => steps.get(at)?.region,
        _ => None,
    }
}

/// The domino the hint says to take back.
pub fn wrong(hint: &Hint) -> Option<usize> {
    match hint {
        Hint::Lift(index) | Hint::SwapBack(index) => Some(*index),
        _ => None,
    }
}

/// A domino by what is on it. Sentences add "domino" where it reads better.
fn name(domino: Domino) -> String {
    format!("{} and {}", domino.first(), domino.second())
}

fn place(cell: Cell) -> String {
    format!("row {} column {}", cell.row + 1, cell.col + 1)
}

fn put(placement: Placement) -> String {
    let [(a, x), (b, y)] = placement.halves();
    format!(
        "put the {} domino with the {x} on {} and the {y} on {}",
        name(placement.domino()),
        place(a),
        place(b),
    )
}

/// What a rule asks, to follow "the region that".
fn needs(rule: Rule) -> String {
    match rule {
        Rule::Sum(target) => format!("adds up to {target}"),
        Rule::GreaterThan(target) => format!("adds up to more than {target}"),
        Rule::LessThan(target) => format!("adds up to less than {target}"),
        Rule::AllEqual => "has every half matching".to_string(),
        Rule::AllDifferent => "has every half different".to_string(),
        Rule::Near(target) => format!("adds up to {target}, give or take 1"),
    }
}

/// The values whose bits are set, as "5" or "1, 2, or 6".
fn any_of(values: u8) -> String {
    let all: Vec<String> = (0..7u8)
        .filter(|&value| values & (1 << value) != 0)
        .map(|value| value.to_string())
        .collect();
    match all.as_slice() {
        [] => String::new(),
        [one] => one.clone(),
        [one, two] => format!("{one} or {two}"),
        [rest @ .., last] => format!("{}, or {last}", rest.join(", ")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(col: u8) -> Cell {
        Cell { row: 0, col }
    }

    fn step(technique: Technique, conclusion: Conclusion) -> String {
        let step = Step {
            technique,
            region: Some(0),
            conclusion,
        };
        explain(step, Some(Rule::Sum(7)))
    }

    #[test]
    fn every_kind_of_step_has_a_plain_sentence() {
        let domino = Domino::new(3, 4).expect("a domino");
        let down = Placement::new(domino, at(0), at(1)).expect("beside");
        let out = Conclusion::RuleOut {
            cell: at(0),
            values: 0b110_0000,
        };
        let cases = [
            (
                Technique::OnlyFit,
                Conclusion::Place(down),
                "Only one domino can fill this spot, so put the 3 and 4 domino with the 3 \
                 on row 1 column 1 and the 4 on row 1 column 2.",
            ),
            (
                Technique::OnlyFit,
                Conclusion::Separate(at(0), at(1)),
                "A cell next to these has only one partner left, so no domino covers both \
                 row 1 column 1 and row 1 column 2.",
            ),
            (
                Technique::NoRoom,
                Conclusion::Separate(at(0), at(1)),
                "A domino across row 1 column 1 and row 1 column 2 would cut off an odd \
                 number of cells, so none goes there.",
            ),
            (
                Technique::RegionLimit,
                out,
                "The half on row 1 column 1 cannot be 5 or 6, as the region that adds up \
                 to 7 could not be met with it.",
            ),
            (
                Technique::OnlySpot,
                Conclusion::Together(domino, at(0), at(1)),
                "The 3 and 4 has only one place left: row 1 column 1 and row 1 column 2, \
                 one way round or the other.",
            ),
            (
                Technique::OnlySpot,
                Conclusion::Place(down),
                "The 3 and 4 fits in only one place, so put the 3 and 4 domino with the 3 \
                 on row 1 column 1 and the 4 on row 1 column 2.",
            ),
            (
                Technique::TrayCount,
                out,
                "The half on row 1 column 1 cannot be 5 or 6, as the halves left in the \
                 tray cannot complete the region that adds up to 7 with it.",
            ),
            (
                Technique::Contradiction,
                Conclusion::Not(down),
                "Suppose the 3 and 4 went with the 3 on row 1 column 1 and the 4 on row 1 \
                 column 2. That leads to a dead end, so it does not go there that way round.",
            ),
        ];
        for (technique, conclusion, words) in cases {
            assert_eq!(step(technique, conclusion), words);
        }
    }

    #[test]
    fn values_are_listed_as_a_person_would() {
        assert_eq!(any_of(1), "0");
        assert_eq!(any_of(0b11), "0 or 1");
        assert_eq!(any_of(0b100_0110), "1, 2, or 6");
    }
}
