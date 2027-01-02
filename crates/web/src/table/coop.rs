//! What a board shared with a friend adds: whose each domino is, and pings.
//! The engine says who may move what, and the room carries the pings.

use engine::{Cell, Ping, Pinged, SEATS, owner};
use leptos::ev::KeyboardEvent;
use leptos::prelude::*;

use super::Table;

/// A ping that is waiting to be told which cell it is about.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Pointing {
    Look,
    Need,
}

impl Pointing {
    fn at(self, cell: Cell) -> Ping {
        match self {
            Pointing::Look => Ping::Look(cell),
            Pointing::Need => Ping::Need(cell),
        }
    }
}

/// The words of a preset ping.
fn words(ping: Ping) -> &'static str {
    match ping {
        Ping::Look(_) => "Look here",
        Ping::Need(_) => "I need this cell",
        Ping::YourTurn => "Your turn",
        Ping::Nice => "Nice",
    }
}

fn place(cell: Cell) -> String {
    format!("row {} column {}", cell.row + 1, cell.col + 1)
}

impl Table {
    /// Whether this player may move a domino.
    pub(super) fn mine(self, index: usize) -> bool {
        self.shared
            .is_none_or(|shared| !shared.together() || owner(index) == shared.seat)
    }

    /// What the other player is called.
    pub(super) fn partner(self) -> String {
        let named = self.shared.and_then(|shared| {
            let other = (shared.seat + 1) % SEATS;
            shared.names.with(|names| names.get(other).cloned())
        });
        named.unwrap_or_else(|| "your friend".to_string())
    }

    /// The other player's latest ping, while the board is still being solved.
    fn heard(self) -> Option<Pinged> {
        let shared = self.shared?;
        if self.solved() {
            return None;
        }
        shared.pings.with(|pings| {
            let mut theirs = pings.iter().filter(|sent| sent.seat != shared.seat);
            theirs.next().copied()
        })
    }

    fn send_ping(self, ping: Ping) {
        let Some(shared) = self.shared else {
            return;
        };
        self.pointing.set(None);
        let at = ping.cell().map(|at| format!(", {}", place(at)));
        self.said
            .set(format!("Sent: {}{}", words(ping), at.unwrap_or_default()));
        shared.on_ping.run(ping);
    }

    /// A press on one of the two pings that point. Pressing it again puts it
    /// back.
    fn point(self, pointing: Pointing) {
        let now = (self.pointing.get_untracked() != Some(pointing)).then_some(pointing);
        self.pointing.set(now);
        let prompt = match now {
            Some(_) => "Choose a cell on the board",
            None => "Put back",
        };
        self.said.set(prompt.to_string());
    }
}

/// The four pings, and what the other player last sent.
#[component]
pub(super) fn PingBar(table: Table) -> impl IntoView {
    let shared = table.shared;
    // Nothing is said to an empty seat, or after the room has ended.
    let live = Memo::new(move |_| {
        shared.is_some_and(|shared| shared.names.with(Vec::len) >= SEATS) && !table.solved()
    });
    let pointer = move |pointing: Pointing, class: &'static str, ping: &'static str| {
        view! {
            <button
                type="button"
                class=class
                aria-pressed=move || (table.pointing.get() == Some(pointing)).to_string()
                on:click=move |_| table.point(pointing)
            >
                {ping}
            </button>
        }
    };
    let plain = move |ping: Ping, class: &'static str| {
        view! {
            <button type="button" class=class on:click=move |_| table.send_ping(ping)>
                {words(ping)}
            </button>
        }
    };
    let said = move || {
        let sent = table.heard()?;
        let at = sent.ping.cell().map(|at| format!(" ({})", place(at)));
        Some(format!(
            "{}: “{}”{}",
            table.partner(),
            words(sent.ping),
            at.unwrap_or_default()
        ))
    };
    view! {
        {move || {
            live.get()
                .then(|| {
                    view! {
                        <div class="pings" role="group" aria-label="Pings">
                            {pointer(Pointing::Look, "ping-look", "Look here")}
                            {pointer(Pointing::Need, "ping-need", "I need this cell")}
                            {plain(Ping::YourTurn, "ping-turn")}
                            {plain(Ping::Nice, "ping-nice")}
                        </div>
                    }
                })
        }}
        <p class="ping-heard" role="status">{said}</p>
    }
}

/// While a ping waits for a cell, a button over each one.
#[component]
pub(super) fn PingTargets(table: Table, cells: Vec<Cell>) -> impl IntoView {
    move || {
        let pointing = table.pointing.get().filter(|_| !table.solved())?;
        let buttons = cells
            .iter()
            .map(|&cell| {
                let key = move |event: KeyboardEvent| {
                    if event.key() == "Escape" {
                        table.point(pointing);
                    }
                };
                view! {
                    <button
                        type="button"
                        class="point"
                        style=format!("--col:{};--row:{}", cell.col, cell.row)
                        data-row=cell.row
                        data-col=cell.col
                        aria-label=format!("{}, {}", words(pointing.at(cell)), place(cell))
                        on:click=move |_| table.send_ping(pointing.at(cell))
                        on:keydown=key
                    ></button>
                }
            })
            .collect_view();
        Some(buttons)
    }
}

/// A ring round the cell the other player is pointing at. The words are in
/// [`PingBar`].
#[component]
pub(super) fn PingMark(table: Table) -> impl IntoView {
    move || {
        let cell = table.heard()?.ping.cell()?;
        let at = format!("--col:{};--row:{}", cell.col, cell.row);
        Some(view! { <span class="ping-mark" style=at aria-hidden="true"></span> })
    }
}
