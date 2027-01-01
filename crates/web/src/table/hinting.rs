//! The hint button, what it says, and what it marks on the board.

use engine::{Cell, Hint};
use leptos::prelude::*;

use super::{Play, Table};
use crate::hint;

/// A hint on the page, or why there is none.
#[derive(Clone)]
pub(super) enum Shown {
    Hint {
        hint: Hint,
        /// Which of its sentences is showing.
        at: usize,
    },
    Refused(String),
}

impl Table {
    /// Asks for a hint, unless one is showing or the board is finished with.
    fn ask(self) {
        let over = self.play.with_untracked(Play::over);
        let busy = self.drag.get_untracked().is_some();
        if over || busy || self.hint.get_untracked().is_some() {
            return;
        }
        let mut next = self.play.get_untracked();
        match next.hint() {
            Ok(hint) => {
                self.hint.set(Some(Shown::Hint { hint, at: 0 }));
                self.play.set(next);
                self.started.set(true);
                self.sync();
                // A run has paid a lift for it.
                self.save();
            }
            Err(why) => self.hint.set(Some(Shown::Refused(why))),
        }
    }

    /// Moves to the sentence before or after, staying among them.
    fn turn_page(self, by: isize) {
        self.hint.update(|shown| {
            if let Some(Shown::Hint { hint, at }) = shown {
                let last = hint::length(hint) - 1;
                *at = at.saturating_add_signed(by).min(last);
            }
        });
    }

    /// The class of the frame on a cell the hint is about.
    pub(super) fn mark(self, cell: Cell) -> Option<&'static str> {
        self.hint.with(|shown| {
            let Some(Shown::Hint { hint, at }) = shown else {
                return None;
            };
            self.play.with(|play| {
                let game = play.game();
                if hint::cells(hint, *at, game).contains(&cell) {
                    return Some("hint-cell");
                }
                let region = game.board().regions().get(hint::region(hint, *at)?)?;
                region.cells.contains(&cell).then_some("hint-region")
            })
        })
    }

    pub(super) fn is_wrong(self, index: usize) -> bool {
        self.hint.with(|shown| {
            matches!(shown, Some(Shown::Hint { hint, .. }) if hint::wrong(hint) == Some(index))
        })
    }
}

#[component]
pub(super) fn HintButton(table: Table, in_run: bool) -> impl IntoView {
    let idle = move || table.hint.with(Option::is_some) || table.play.with(Play::over);
    view! {
        <button
            type="button"
            class="hint"
            aria-disabled=move || idle().to_string()
            on:click=move |_| table.ask()
        >
            {if in_run { "Hint (1 lift)" } else { "Hint" }}
        </button>
    }
}

/// The hint's sentence, and its steps to page through.
#[component]
pub(super) fn HintPanel(table: Table) -> impl IntoView {
    let words = move || {
        table.hint.with(|shown| match shown {
            Some(Shown::Hint { hint, at }) => table
                .play
                .with(|play| hint::sentence(hint, *at, play.game())),
            Some(Shown::Refused(why)) => why.clone(),
            None => String::new(),
        })
    };
    // Which sentence, and of how many, when there are several.
    let page = Memo::new(move |_| {
        table.hint.with(|shown| match shown {
            Some(Shown::Hint { hint, at }) if hint::length(hint) > 1 => {
                Some((*at, hint::length(hint)))
            }
            _ => None,
        })
    });
    let shown = move || table.hint.with(Option::is_some);
    // The buttons stay while the number changes, so one keeps the focus.
    let several = Memo::new(move |_| page.get().is_some());
    view! {
        <div class:panel=shown class:hint-panel=shown>
            <p role="status">{words}</p>
            {move || {
                several
                    .get()
                    .then(|| {
                        let at_start = move || page.get().is_none_or(|(at, _)| at == 0);
                        let at_end = move || page.get().is_none_or(|(at, of)| at + 1 == of);
                        view! {
                            <div class="hint-steps">
                                <button
                                    type="button"
                                    class="hint-back"
                                    aria-disabled=move || at_start().to_string()
                                    on:click=move |_| table.turn_page(-1)
                                >
                                    "Back"
                                </button>
                                <span class="hint-page">
                                    {move || {
                                        page.get().map(|(at, of)| format!("Step {} of {of}", at + 1))
                                    }}
                                </span>
                                <button
                                    type="button"
                                    class="hint-next"
                                    aria-disabled=move || at_end().to_string()
                                    on:click=move |_| table.turn_page(1)
                                >
                                    "Next"
                                </button>
                            </div>
                        }
                    })
            }}
        </div>
    }
}
