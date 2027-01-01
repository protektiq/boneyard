//! The powers of a run. After each board but the last, the player takes one of
//! three. Lifts are gained at once; the rest are held until used.
//!
//! No power can make a solvable board unsolvable: a relaxed rule accepts all
//! it did before, and a swapped domino can always be swapped back.

use std::fmt;

use serde::{Deserialize, Serialize};

use super::{Run, RunError};
use crate::generate::Draw;
use crate::{Domino, MoveError, Rule};

/// The lifts that choosing [`Power::GainLifts`] adds.
pub const GAINED_LIFTS: u32 = 3;

/// How many powers are on offer after a board.
pub const OFFERED: usize = 3;

/// Every power there is.
pub const POWERS: [Power; 5] = [
    Power::GainLifts,
    Power::Reveal,
    Power::SwapValue,
    Power::Relax,
    Power::Unlock,
];

/// Streams of their own, one for each board's offer.
const OFFER_STREAM: u64 = 64;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Power {
    /// Adds [`GAINED_LIFTS`] lifts.
    GainLifts,
    /// Shows one fogged rule.
    Reveal,
    /// Changes the value on one half of a domino.
    SwapValue,
    /// Loosens one number rule by one.
    Relax,
    /// Lets every domino now on the board be changed once for free.
    Unlock,
}

/// One half of a domino, as [`Domino::first`] and [`Domino::second`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Half {
    First,
    Second,
}

/// The powers offered after board `number` of the run a seed names.
pub fn power_offer(seed: u64, number: u32) -> [Power; OFFERED] {
    let mut powers = POWERS;
    Draw::on_stream(seed, OFFER_STREAM + u64::from(number)).shuffle(&mut powers);
    let [one, two, three, ..] = powers;
    [one, two, three]
}

/// The rule that relax turns this one into, if it can be loosened.
pub(super) fn loosened(rule: Rule) -> Option<Rule> {
    match rule {
        Rule::Sum(target) => Some(Rule::Near(target)),
        Rule::GreaterThan(target) => target.checked_sub(1).map(Rule::GreaterThan),
        Rule::LessThan(target) => target.checked_add(1).map(Rule::LessThan),
        Rule::Near(_) | Rule::AllEqual | Rule::AllDifferent => None,
    }
}

/// Why a power that is held could not be used as asked. It is not used up.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PowerError {
    NoSuchRegion(usize),
    /// There is nothing to reveal.
    NotHidden(usize),
    /// A hidden rule cannot be relaxed.
    Hidden(usize),
    /// The region has no number rule that can be loosened.
    CannotRelax(usize),
    /// A half is 0 to 6.
    BadValue(u8),
    /// The half already shows that value.
    SameValue,
    /// The domino has not been swapped.
    NotSwapped(usize),
    /// No domino on the board is locked.
    NothingLocked,
}

impl fmt::Display for PowerError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            PowerError::NoSuchRegion(region) => write!(f, "there is no region {region}"),
            PowerError::NotHidden(_) => write!(f, "that rule already shows"),
            PowerError::Hidden(_) => write!(f, "that rule is still hidden"),
            PowerError::CannotRelax(_) => write!(f, "that rule cannot be relaxed"),
            PowerError::BadValue(value) => write!(f, "a domino half must be 0 to 6, not {value}"),
            PowerError::SameValue => write!(f, "that half already shows that value"),
            PowerError::NotSwapped(_) => write!(f, "that domino has not been swapped"),
            PowerError::NothingLocked => write!(f, "no domino is locked"),
        }
    }
}

impl Run {
    /// The powers to choose from, while this board is solved and none has been
    /// taken. The last board offers none, as solving it ends the run.
    pub fn offer(&self) -> Option<[Power; OFFERED]> {
        let waiting = self.end.is_none() && !self.chosen && self.game.is_solved();
        waiting.then(|| power_offer(self.seed, self.number))
    }

    /// Takes one of the powers on offer.
    pub fn choose(&mut self, power: Power) -> Result<(), RunError> {
        if self.end.is_some() {
            return Err(RunError::Over);
        }
        if !self.game.is_solved() {
            return Err(RunError::NotSolved);
        }
        if !self.offer().is_some_and(|offer| offer.contains(&power)) {
            return Err(RunError::NotOffered);
        }
        if power == Power::GainLifts {
            self.lifts = self.lifts.saturating_add(GAINED_LIFTS);
        } else {
            *self.held.entry(power).or_default() += 1;
        }
        self.chosen = true;
        Ok(())
    }

    /// How many of a power are waiting to be used.
    pub fn held(&self, power: Power) -> u32 {
        self.held.get(&power).copied().unwrap_or(0)
    }

    /// Shows a fogged region's rule, or that it has none.
    pub fn reveal(&mut self, region: usize) -> Result<(), RunError> {
        self.use_power(Power::Reveal, |run| {
            run.rule_of(region)?;
            if run.game.is_revealed(region) {
                return Err(RunError::Power(PowerError::NotHidden(region)));
            }
            run.game.reveal(region);
            Ok(())
        })
    }

    /// Loosens a rule that shows: an exact sum may be out by one, and a limit
    /// moves out by one.
    pub fn relax(&mut self, region: usize) -> Result<(), RunError> {
        self.use_power(Power::Relax, |run| {
            let rule = run.rule_of(region)?;
            // Said first, so a refusal gives nothing away about a hidden rule.
            if !run.game.is_revealed(region) {
                return Err(RunError::Power(PowerError::Hidden(region)));
            }
            let looser = rule.and_then(loosened);
            let looser = looser.ok_or(RunError::Power(PowerError::CannotRelax(region)))?;
            run.game.set_rule(region, looser);
            Ok(())
        })
    }

    /// Changes one half of a domino, wherever it is and locked or not. It stays
    /// there, and [`Run::swap_back`] undoes the change for free.
    pub fn swap_value(&mut self, index: usize, half: Half, value: u8) -> Result<(), RunError> {
        self.use_power(Power::SwapValue, |run| {
            let old = run.domino(index)?;
            let (first, second) = match half {
                Half::First => (value, old.second()),
                Half::Second => (old.first(), value),
            };
            let new = Domino::new(first, second)
                .map_err(|_| RunError::Power(PowerError::BadValue(value)))?;
            if new == old {
                return Err(RunError::Power(PowerError::SameValue));
            }
            run.swapped.entry(index).or_insert(old);
            run.game.set_domino(index, new);
            Ok(())
        })
    }

    /// Gives a swapped domino its own values again. This costs nothing, so a
    /// swap can never leave a board that cannot be solved.
    pub fn swap_back(&mut self, index: usize) -> Result<(), RunError> {
        self.in_play()?;
        self.domino(index)?;
        let old = self
            .swapped
            .remove(&index)
            .ok_or(RunError::Power(PowerError::NotSwapped(index)))?;
        self.game.set_domino(index, old);
        self.check_won();
        Ok(())
    }

    /// What a swapped domino showed to begin with.
    pub fn swapped_from(&self, index: usize) -> Option<Domino> {
        self.swapped.get(&index).copied()
    }

    /// Frees every domino on the board: each can be changed once at no cost,
    /// and locks again as usual once it has been.
    pub fn unlock_board(&mut self) -> Result<(), RunError> {
        self.use_power(Power::Unlock, |run| {
            let count = run.game.dominoes().len();
            if !(0..count).any(|index| run.is_locked(index)) {
                return Err(RunError::Power(PowerError::NothingLocked));
            }
            run.freed = (0..count)
                .filter(|&index| run.game.placement(index).is_some())
                .collect();
            Ok(())
        })
    }

    /// Powers and swaps act on a board that is still being played.
    fn in_play(&self) -> Result<(), RunError> {
        if self.end.is_some() {
            return Err(RunError::Over);
        }
        if self.game.is_solved() {
            return Err(RunError::Move(MoveError::Solved));
        }
        Ok(())
    }

    /// Spends one of a held power, if `apply` accepts. It must change nothing
    /// when it refuses.
    fn use_power(
        &mut self,
        power: Power,
        apply: impl FnOnce(&mut Run) -> Result<(), RunError>,
    ) -> Result<(), RunError> {
        self.in_play()?;
        let left = self.held(power).checked_sub(1);
        let left = left.ok_or(RunError::NotHeld(power))?;
        apply(self)?;
        self.held.insert(power, left);
        self.check_won();
        Ok(())
    }

    fn rule_of(&self, region: usize) -> Result<Option<Rule>, RunError> {
        let found = self.game.board().regions().get(region);
        let found = found.ok_or(RunError::Power(PowerError::NoSuchRegion(region)))?;
        Ok(found.rule)
    }

    fn domino(&self, index: usize) -> Result<Domino, RunError> {
        let found = self.game.dominoes().get(index).copied();
        found.ok_or(RunError::Move(MoveError::NoSuchDomino(index)))
    }
}
