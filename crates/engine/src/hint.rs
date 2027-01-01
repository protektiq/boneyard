//! Hints. A domino that no solution can keep is pointed at first; otherwise
//! the hint is the deduction that leads to the next domino.

use crate::{Conclusion, Game, Placement, Step};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Hint {
    /// This domino, by its place in [`Game::dominoes`], is a mistake.
    Lift(usize),
    /// A run's swap of this domino leaves no way to solve the board.
    SwapBack(usize),
    /// Steps in order from the board as it is, the last of which says where a
    /// domino goes: a [`Conclusion::Place`] or a [`Conclusion::Together`].
    Deduce(Vec<Step>),
    /// Logic cannot choose, as the board now has more than one answer. This is
    /// where one of them has a domino.
    Try(Placement),
}

impl Game {
    /// The next thing to tell a player. There is none once the board is solved,
    /// or if it cannot be solved even when empty.
    ///
    /// A fogged rule is never read for a deduction. It does count in finding a
    /// mistake, but a domino shows the rules of every region it is in.
    pub fn hint(&self) -> Option<Hint> {
        if self.is_solved() {
            return None;
        }
        if !self.can_finish() {
            return self.mistake().map(Hint::Lift);
        }
        let visible: Vec<bool> = (0..self.board().regions().len())
            .map(|region| self.is_revealed(region))
            .collect();
        let steps = self
            .board()
            .deduce_from(self.dominoes(), &self.placements(), &visible);
        if steps.last().is_some_and(|step| {
            matches!(
                step.conclusion,
                Conclusion::Place(_) | Conclusion::Together(..)
            )
        }) {
            return Some(Hint::Deduce(steps));
        }
        self.any_next().map(Hint::Try)
    }

    /// Whether the dominoes that are down can all stay where they are.
    pub(crate) fn can_finish(&self) -> bool {
        let placed = self.placements();
        !self
            .board()
            .solve_from(self.dominoes(), &placed, 1)
            .is_empty()
    }

    /// A domino to lift from a board that cannot be finished: one whose lifting
    /// is enough, or else one that is wrong by itself, or else the first that
    /// does not go with those before it.
    fn mistake(&self) -> Option<usize> {
        let down: Vec<usize> = (0..self.dominoes().len())
            .filter(|&index| self.placement(index).is_some())
            .collect();
        let keeping = |kept: &[usize]| {
            let mut trial = self.clone();
            for &index in &down {
                if !kept.contains(&index) {
                    // It is down, so it can be removed.
                    let _ = trial.remove(index);
                }
            }
            trial.can_finish()
        };
        // Nothing to lift helps a board that has no answer when empty.
        if !keeping(&[]) {
            return None;
        }
        let without = |out: usize| -> Vec<usize> {
            down.iter().copied().filter(|&index| index != out).collect()
        };
        if let Some(&index) = down.iter().find(|&&index| keeping(&without(index))) {
            return Some(index);
        }
        if let Some(&index) = down.iter().find(|&&index| !keeping(&[index])) {
            return Some(index);
        }
        let mut kept = Vec::new();
        down.iter().copied().find(|&index| {
            kept.push(index);
            !keeping(&kept)
        })
    }

    /// Where some solution has a domino that is not down yet.
    fn any_next(&self) -> Option<Placement> {
        let cells = self
            .board()
            .regions()
            .iter()
            .flat_map(|region| &region.cells);
        for index in 0..self.dominoes().len() {
            if self.placement(index).is_some() {
                continue;
            }
            let mut trial = self.clone();
            for _ in 0..4 {
                for &at in cells.clone() {
                    let mut next = trial.clone();
                    if next.place(index, at).is_ok() && next.can_finish() {
                        return next.placement(index);
                    }
                }
                // A domino in the tray always turns.
                let _ = trial.rotate(index);
            }
        }
        None
    }
}
