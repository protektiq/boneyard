//! A run in progress as JSON: the current board as it was dealt, and all that
//! play and powers have changed since. Reading checks that the changes are ones
//! a run could have made.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use super::powers::loosened;
use super::{Power, RUN_BOARDS, Run, RunEnd};
use crate::save::{PieceData, PuzzleData, hidden, pieces, read, set_out, write};
use crate::{Board, Domino, JsonError, Puzzle, Rule};

/// The version written into every saved run.
pub const RUN_SAVE_VERSION: u32 = 1;

/// A run as it is kept between visits.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SavedRun {
    pub run: Run,
    /// The current board as it was dealt.
    pub puzzle: Puzzle,
    /// Whether a move has been made on this board, which starts its clock.
    pub started: bool,
    /// The time on this board's clock.
    pub elapsed_ms: u64,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct RunData {
    version: u32,
    seed: u64,
    length: u32,
    number: u32,
    lifts: u32,
    chosen: bool,
    end: Option<RunEnd>,
    held: Vec<(Power, u32)>,
    puzzle: PuzzleData,
    /// Each region's rule now, which relax may have loosened.
    rules: Vec<Option<Rule>>,
    /// Each domino now, which a swap may have changed.
    dominoes: Vec<[u8; 2]>,
    /// The swapped dominoes, and what each showed to begin with.
    swapped: Vec<(usize, [u8; 2])>,
    pieces: Vec<PieceData>,
    hidden: Vec<usize>,
    newest: Option<usize>,
    freed: Vec<usize>,
    started: bool,
    elapsed_ms: u64,
}

fn halves(domino: Domino) -> [u8; 2] {
    [domino.first(), domino.second()]
}

impl SavedRun {
    pub fn to_json(&self) -> String {
        let run = &self.run;
        write(&RunData {
            version: RUN_SAVE_VERSION,
            seed: run.seed,
            length: run.length,
            number: run.number,
            lifts: run.lifts,
            chosen: run.chosen,
            end: run.end,
            held: run.held.iter().map(|(&power, &n)| (power, n)).collect(),
            puzzle: PuzzleData::from(&self.puzzle),
            rules: run.game.board().regions().iter().map(|r| r.rule).collect(),
            dominoes: run.game.dominoes().iter().copied().map(halves).collect(),
            swapped: (run.swapped.iter())
                .map(|(&index, &old)| (index, halves(old)))
                .collect(),
            pieces: pieces(&run.game),
            hidden: hidden(&run.game),
            newest: run.newest,
            freed: run.freed.iter().copied().collect(),
            started: self.started,
            elapsed_ms: self.elapsed_ms,
        })
    }

    pub fn from_json(text: &str) -> Result<SavedRun, JsonError> {
        let data: RunData = read(text, RUN_SAVE_VERSION)?;
        let damaged = JsonError::Damaged;
        let puzzle = data.puzzle.puzzle()?;
        if !(1..=RUN_BOARDS).contains(&data.length) || !(1..=data.length).contains(&data.number) {
            return Err(damaged("no such board in the run"));
        }
        let board = relaxed(&puzzle.board, &data.rules)?;

        let domino = |[a, b]: [u8; 2]| Domino::new(a, b).map_err(|_| damaged("a bad domino"));
        let dominoes = (data.dominoes.iter())
            .map(|&values| domino(values))
            .collect::<Result<Vec<_>, _>>()?;
        let mut swapped = BTreeMap::new();
        for &(index, old) in &data.swapped {
            swapped.insert(index, domino(old)?);
        }
        // Only a swapped domino differs from the one dealt.
        if dominoes.len() != puzzle.dominoes.len()
            || swapped.keys().any(|&index| index >= dominoes.len())
            || (0..dominoes.len()).any(|index| {
                puzzle.dominoes[index] != *swapped.get(&index).unwrap_or(&dominoes[index])
            })
        {
            return Err(damaged("the tray is not the one dealt"));
        }

        let game = set_out(&board, &dominoes, &data.pieces, &data.hidden)?;
        let freed: BTreeSet<usize> = data.freed.iter().copied().collect();
        let mut marked = freed.iter().copied().chain(data.newest);
        if marked.any(|index| game.placement(index).is_none()) {
            return Err(damaged("a mark on a domino that is not down"));
        }
        let won = data.number == data.length && game.is_solved();
        if (data.end == Some(RunEnd::Won)) != won {
            return Err(damaged("a run won without its last board"));
        }
        Ok(SavedRun {
            run: Run {
                seed: data.seed,
                game,
                newest: data.newest,
                freed,
                swapped,
                held: data.held.into_iter().collect(),
                chosen: data.chosen,
                lifts: data.lifts,
                number: data.number,
                length: data.length,
                end: data.end,
            },
            puzzle,
            started: data.started,
            elapsed_ms: data.elapsed_ms,
        })
    }
}

/// The dealt board with its rules as they are now: each the same, or loosened
/// some number of times.
fn relaxed(board: &Board, rules: &[Option<Rule>]) -> Result<Board, JsonError> {
    let damaged = JsonError::Damaged("a rule no power could have made");
    if rules.len() != board.regions().len() {
        return Err(damaged);
    }
    let mut changed = board.clone();
    for (number, (region, &now)) in board.regions().iter().zip(rules).enumerate() {
        let reachable = std::iter::successors(region.rule, |&rule| loosened(rule))
            .any(|rule| Some(rule) == now);
        match now {
            Some(rule) if reachable => changed.set_rule(number, rule),
            None if region.rule.is_none() => {}
            _ => return Err(damaged),
        }
    }
    Ok(changed)
}
