//! A game that remembers its moves, so they can be taken back.

use crate::{Game, MoveError};

/// A game in progress with the states it has been through. Once the board is
/// solved it is frozen: only [`History::reset`] changes it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct History {
    game: Game,
    past: Vec<Game>,
}

impl History {
    pub fn new(game: Game) -> History {
        History {
            game,
            past: Vec::new(),
        }
    }

    /// A history as it was saved, with its earlier states oldest first.
    pub(crate) fn resume(game: Game, past: Vec<Game>) -> History {
        History { game, past }
    }

    pub(crate) fn past(&self) -> &[Game] {
        &self.past
    }

    pub fn game(&self) -> &Game {
        &self.game
    }

    /// Makes a move. Returns whether it changed anything, and only a change
    /// can be undone. A refused move changes nothing.
    pub fn act(
        &mut self,
        step: impl FnOnce(&mut Game) -> Result<(), MoveError>,
    ) -> Result<bool, MoveError> {
        if self.game.is_solved() {
            return Err(MoveError::Solved);
        }
        let mut next = self.game.clone();
        step(&mut next)?;
        if next == self.game {
            return Ok(false);
        }
        self.past.push(std::mem::replace(&mut self.game, next));
        Ok(true)
    }

    pub fn can_undo(&self) -> bool {
        !self.past.is_empty() && !self.game.is_solved()
    }

    /// Takes back the last move, if it can. A rule it revealed stays revealed.
    pub fn undo(&mut self) -> bool {
        if !self.can_undo() {
            return false;
        }
        match self.past.pop() {
            Some(mut last) => {
                last.keep_revealed(&self.game);
                self.game = last;
                true
            }
            None => false,
        }
    }

    pub fn can_reset(&self) -> bool {
        !self.game.placements().is_empty()
    }

    /// Sends every domino back to the tray. This is a move that can be undone,
    /// unless the board was solved: then the game starts over with nothing to
    /// undo, and this returns true.
    pub fn reset(&mut self) -> bool {
        if !self.can_reset() {
            return false;
        }
        let over = self.game.is_solved();
        let before = self.game.clone();
        for index in 0..self.game.dominoes().len() {
            // A domino already in the tray is refused, which is fine.
            let _ = self.game.remove(index);
        }
        if over {
            self.past.clear();
        } else {
            self.past.push(before);
        }
        over
    }
}
