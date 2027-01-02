//! What a run puts around its board: lifts and the seed, the powers in hand,
//! the choice between boards, and how it ended.

use engine::{GAINED_LIFTS, Half, Power, Run, RunEnd, RunError};
use leptos::prelude::*;

use super::{Play, Table};
use crate::run_start::SeedCode;

/// What the page does for a run that the table cannot.
#[derive(Clone, Copy)]
pub struct RunActions {
    /// Deals the board after this solved one.
    pub on_next: Callback<Run>,
    /// Goes back to where a run starts.
    pub on_new: Callback<()>,
}

fn name(power: Power) -> &'static str {
    match power {
        Power::GainLifts => "More lifts",
        Power::Reveal => "Reveal a rule",
        Power::SwapValue => "Swap a value",
        Power::Relax => "Relax a rule",
        Power::Unlock => "Unlock the board",
    }
}

fn effect(power: Power) -> String {
    match power {
        Power::GainLifts => format!("{GAINED_LIFTS} more lifts, now."),
        Power::Reveal => "Lift the fog from one region.".to_string(),
        Power::SwapValue => "Change one half of one domino.".to_string(),
        Power::Relax => "A sum may be out by 1, or a limit moves by 1.".to_string(),
        Power::Unlock => "Change each domino on the board once for free.".to_string(),
    }
}

impl Table {
    /// Reads the run, if that is what is on the table.
    fn run<T: Default>(self, read: impl FnOnce(&Run) -> T) -> T {
        self.play.with(|play| match play {
            Play::Run(run) => read(run),
            Play::Free(_) | Play::Shared(_) => T::default(),
        })
    }

    /// [`Table::run`] for something that will not change, read once.
    fn peek<T: Default>(self, read: impl FnOnce(&Run) -> T) -> T {
        untrack(|| self.run(read))
    }

    /// Changes the run and keeps it, if the engine allows the change, and says
    /// what happened either way.
    fn change_run(
        self,
        change: impl FnOnce(&mut Run) -> Result<(), RunError>,
        done: &str,
    ) -> Option<Run> {
        let Play::Run(mut run) = self.play.get_untracked() else {
            return None;
        };
        if self.drag.get_untracked().is_some() {
            return None;
        }
        if let Err(error) = change(&mut run) {
            self.said.set(error.to_string());
            return None;
        }
        let next = Play::Run(run.clone());
        let revealed = self.uncovered(next.game());
        self.said.set(done.to_string() + &revealed);
        self.armed.set(None);
        self.hint.set(None);
        self.play.set(next);
        self.sync();
        self.save();
        Some(*run)
    }

    /// Whether the armed power can be used on a region, tried on a copy.
    pub(super) fn can_target(self, power: Power, region: usize) -> bool {
        self.run(|run| {
            let mut trial = run.clone();
            match power {
                Power::Reveal => trial.reveal(region).is_ok(),
                Power::Relax => trial.relax(region).is_ok(),
                _ => false,
            }
        })
    }

    pub(super) fn target(self, power: Power, region: usize) {
        match power {
            Power::Reveal => self.change_run(|run| run.reveal(region), "Rule revealed"),
            Power::Relax => self.change_run(|run| run.relax(region), "Rule relaxed"),
            _ => None,
        };
    }

    /// A press on a held power. Unlock acts at once; the others first ask
    /// what to act on.
    fn pick_up(self, power: Power) {
        if power == Power::Unlock {
            self.change_run(Run::unlock_board, "The board is unlocked");
            return;
        }
        let now = (self.armed.get_untracked() != Some(power)).then_some(power);
        self.armed.set(now);
        let prompt = match now {
            Some(Power::Reveal) => "Choose a hidden region on the board",
            Some(Power::Relax) => "Choose a rule on the board",
            Some(Power::SwapValue) => "Choose a domino, a half, and its new value",
            _ => "Put back",
        };
        self.said.set(prompt.to_string());
    }

    fn choose(self, power: Power, on_next: Callback<Run>) {
        let taken = format!("{} taken", name(power));
        if let Some(run) = self.change_run(|run| run.choose(power), &taken) {
            on_next.run(run);
        }
    }
}

/// The lifts left, the seed, and giving up.
#[component]
pub(super) fn RunBar(table: Table) -> impl IntoView {
    let lifts = move || format!("Lifts {}", table.run(Run::lifts));
    let ended = move || table.run(|run| run.end().is_some());
    let sure = RwSignal::new(false);
    let give_up = move |_| {
        if ended() {
            return;
        }
        if !sure.get_untracked() {
            sure.set(true);
            return;
        }
        table.change_run(
            |run| {
                run.give_up();
                Ok(())
            },
            "You gave up",
        );
    };
    let seed = table.peek(Run::seed);
    let version = table.puzzle.with_value(|puzzle| puzzle.generator_version);
    view! {
        <p class="readout lifts">{lifts}</p>
        <button
            type="button"
            class="give-up"
            aria-disabled=move || ended().to_string()
            on:click=give_up
            on:blur=move |_| sure.set(false)
        >
            {move || if sure.get() && !ended() { "Really give up?" } else { "Give up" }}
        </button>
        // Once the run has ended, the result shows the seed.
        {move || (!ended()).then(|| view! { <SeedCode version seed/> })}
    }
}

/// The powers held for this board, and any swap that can be taken back.
#[component]
pub(super) fn Powers(table: Table) -> impl IntoView {
    let live = Memo::new(move |_| table.play.with(|play| !play.over()));
    let held = move || {
        engine::POWERS
            .into_iter()
            .filter_map(|power| {
                let count = table.run(|run| run.held(power));
                (count > 0 && live.get()).then(|| {
                    view! {
                        <button
                            type="button"
                            class="power"
                            data-power=format!("{power:?}")
                            aria-pressed=move || (table.armed.get() == Some(power)).to_string()
                            on:click=move |_| table.pick_up(power)
                        >
                            {format!("{} ×{count}", name(power))}
                        </button>
                    }
                })
            })
            .collect_view()
    };
    let backs = move || {
        if !live.get() {
            return None;
        }
        let swapped: Vec<_> = table.run(|run| {
            (0..run.game().dominoes().len())
                .filter_map(|index| {
                    let now = run.game().dominoes()[index];
                    Some((index, now, run.swapped_from(index)?))
                })
                .collect()
        });
        let buttons = swapped.into_iter().map(|(index, now, old)| {
            let back = move |_| {
                table.change_run(|run| run.swap_back(index), "Swapped back");
            };
            view! {
                <button type="button" class="swap-back" on:click=back>
                    {format!(
                        "Turn {} and {} back into {} and {}",
                        now.first(),
                        now.second(),
                        old.first(),
                        old.second(),
                    )}
                </button>
            }
        });
        Some(buttons.collect_view())
    };
    let swapping = move || live.get() && table.armed.get() == Some(Power::SwapValue);
    view! {
        <div class="powers" role="group" aria-label="Powers">
            {held}
            {backs}
        </div>
        {move || swapping().then(|| view! { <SwapForm table/> })}
    }
}

#[component]
fn SwapForm(table: Table) -> impl IntoView {
    let dominoes = table.peek(|run| run.game().dominoes().to_vec());
    let index = RwSignal::new(0_usize);
    let second = RwSignal::new(false);
    let value = RwSignal::new(0_u8);
    let choices = dominoes
        .iter()
        .enumerate()
        .map(|(number, domino)| {
            let words = format!("{} and {}", domino.first(), domino.second());
            view! { <option value=number.to_string()>{words}</option> }
        })
        .collect_view();
    let halves = move || {
        let domino = dominoes[index.get()];
        view! {
            <option value="first">{format!("the {}", domino.first())}</option>
            <option value="second">{format!("the {}", domino.second())}</option>
        }
    };
    let values = (0..=6_u8)
        .map(|n| view! { <option value=n.to_string()>{n}</option> })
        .collect_view();
    let swap = move |_| {
        let half = if second.get_untracked() {
            Half::Second
        } else {
            Half::First
        };
        let (index, value) = (index.get_untracked(), value.get_untracked());
        table.change_run(|run| run.swap_value(index, half, value), "Value swapped");
    };
    view! {
        <div class="swap" role="group" aria-label="Swap a value">
            <label>
                "Domino "
                <select
                    class="swap-domino"
                    on:change=move |event| {
                        index.set(event_target_value(&event).parse().unwrap_or(0));
                        second.set(false);
                    }
                >
                    {choices}
                </select>
            </label>
            <label>
                "Half "
                <select
                    class="swap-half"
                    on:change=move |event| second.set(event_target_value(&event) == "second")
                >
                    {halves}
                </select>
            </label>
            <label>
                "New value "
                <select
                    class="swap-to"
                    on:change=move |event| {
                        value.set(event_target_value(&event).parse().unwrap_or(0));
                    }
                >
                    {values}
                </select>
            </label>
            <button type="button" class="do-swap" on:click=swap>"Swap"</button>
        </div>
    }
}

/// The three powers on offer once a board is solved.
#[component]
pub(super) fn Choice(table: Table, on_next: Callback<Run>) -> impl IntoView {
    let offer = Memo::new(move |_| table.run(Run::offer));
    move || {
        offer.get().map(|offer| {
            let buttons = offer
                .into_iter()
                .map(|power| {
                    view! {
                        <button
                            type="button"
                            class="offer"
                            data-power=format!("{power:?}")
                            on:click=move |_| table.choose(power, on_next)
                        >
                            <strong>{name(power)}</strong>
                            <span>{effect(power)}</span>
                        </button>
                    }
                })
                .collect_view();
            view! {
                <section class="panel choice" aria-label="Choose a power">
                    <h2>"Take one"</h2>
                    {buttons}
                </section>
            }
        })
    }
}

/// How the run ended.
#[component]
pub(super) fn Outcome(table: Table, on_new: Callback<()>) -> impl IntoView {
    let end = Memo::new(move |_| table.run(Run::end));
    let version = table.puzzle.with_value(|puzzle| puzzle.generator_version);
    move || {
        end.get().map(|end| {
            let (title, class) = match end {
                RunEnd::Won => ("You won the run", "panel result won"),
                RunEnd::OutOfLifts => ("Out of lifts", "panel result lost"),
                RunEnd::GaveUp => ("You gave up", "panel result lost"),
            };
            let (solved, length, lifts, seed) = table.peek(|run| {
                let this = u32::from(run.game().is_solved());
                let solved = run.board_number() - 1 + this;
                (solved, run.length(), run.lifts(), run.seed())
            });
            view! {
                <section class=class aria-label="Result">
                    <h2>{title}</h2>
                    <p>{format!("Boards solved: {solved} of {length}. Lifts left: {lifts}.")}</p>
                    <SeedCode version seed/>
                    <button type="button" class="new-run" on:click=move |_| on_new.run(())>
                        "New run"
                    </button>
                </section>
            }
        })
    }
}
