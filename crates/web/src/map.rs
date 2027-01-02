//! A world's map: a row for each step from the start, and the paths between.
//! Which boards are open is the engine's call.

use std::collections::BTreeMap;

use engine::{Progress, World};
use leptos::prelude::*;

/// What a board is called on the map. Nothing about its rules.
pub fn title(world: &World, id: &str) -> String {
    match world.boards.iter().position(|board| board.id == id) {
        Some(at) => format!("Board {}", at + 1),
        None => "The boss".to_string(),
    }
}

/// Where each board is drawn, as a share of the map's width and height in
/// percent: a row for each step from the start.
fn spots(world: &World) -> (BTreeMap<String, (f64, f64)>, usize) {
    // Paths lead from earlier boards, so their rows are already known.
    let mut row_of: BTreeMap<&str, usize> = BTreeMap::new();
    let mut rows: Vec<Vec<&str>> = Vec::new();
    for board in world.all() {
        let row = (board.after.iter())
            .filter_map(|from| row_of.get(from.as_str()))
            .map(|row| row + 1)
            .max()
            .unwrap_or(0);
        row_of.insert(&board.id, row);
        rows.resize_with(rows.len().max(row + 1), Vec::new);
        rows[row].push(&board.id);
    }
    let count = rows.len();
    let spots = (rows.iter().enumerate())
        .flat_map(|(row, ids)| {
            ids.iter().enumerate().map(move |(at, id)| {
                let x = (at as f64 + 0.5) * 100.0 / ids.len() as f64;
                let y = (row as f64 + 0.5) * 100.0 / count as f64;
                (id.to_string(), (x, y))
            })
        })
        .collect();
    (spots, count)
}

#[component]
pub fn Map(
    world: StoredValue<World>,
    progress: RwSignal<Progress>,
    /// Asked for an open board by its id.
    on_open: Callback<String>,
) -> impl IntoView {
    let world = world.get_value();
    let progress = progress.get_untracked();
    let (spots, rows) = spots(&world);

    let paths = world
        .all()
        .flat_map(|board| {
            board.after.iter().map(|from| {
                let (x1, y1) = spots[from];
                let (x2, y2) = spots[&board.id];
                let walked = progress.is_solved(from);
                view! { <line class:walked=walked x1=x1 y1=y1 x2=x2 y2=y2/> }
            })
        })
        .collect_view();
    let nodes = world
        .all()
        .map(|board| {
            let id = board.id.clone();
            let name = title(&world, &id);
            let open = world.is_open(&id, &progress);
            let solved = progress.is_solved(&id);
            let state = if solved {
                "solved"
            } else if open {
                "open"
            } else {
                "locked"
            };
            let (x, y) = spots[&id];
            view! {
                <li style=format!("--x:{x}%;--y:{y}%")>
                    // Marked rather than disabled, so a keyboard player can
                    // still reach it and hear that it is locked.
                    <button
                        type="button"
                        class="node"
                        class:solved=solved
                        data-board=id.clone()
                        aria-disabled=(!open).to_string()
                        aria-label=format!("{name}, {state}")
                        on:click=move |_| on_open.run(id.clone())
                    >
                        {name.clone()}
                        // Not drawn, but keeps the words apart when read.
                        " "
                        <small>{state}</small>
                    </button>
                </li>
            }
        })
        .collect_view();

    view! {
        <section class="map" aria-label="Map" style=format!("--rows:{rows}")>
            <h2>{world.name.clone()}</h2>
            <svg viewBox="0 0 100 100" preserveAspectRatio="none" aria-hidden="true">
                {paths}
            </svg>
            <ol>{nodes}</ol>
        </section>
    }
}
