//! The page: a board, its tray, and a choice of size.

use engine::{Difficulty, GENERATOR_VERSION, Puzzle, SavedGame, generate};
use leptos::prelude::*;
use leptos::web_sys::js_sys::Math;

use crate::deal::{LEVELS, News, Pool, Worker, name};
use crate::store;
use crate::table::PlayTable;

/// The engine takes no randomness of its own, so the page supplies each seed.
pub fn random_seed() -> u64 {
    u64::from((Math::random() * f64::from(u32::MAX)) as u32)
}

/// The seed and difficulty choose the first board, unless a saved game is
/// waiting. `worker` is the script that generates boards; without one the page
/// generates them itself.
#[component]
pub fn App(
    seed: u64,
    difficulty: Difficulty,
    #[prop(optional)] worker: Option<&'static str>,
) -> impl IntoView {
    let restored = store::load();
    let fresh = restored.is_none();
    let mut pool = Pool::default();
    let first = restored.or_else(|| match worker {
        Some(_) => {
            // Nothing is ready yet, so this waits for the worker.
            pool.take(difficulty);
            None
        }
        None => deal_here(seed, difficulty),
    });
    let game = RwSignal::new(first);
    let pool = RwSignal::new(pool);
    let failed = RwSignal::new(false);
    let sender = StoredValue::new_local(None::<Worker>);

    let ask = move |level, seed| {
        sender.with_value(|sender| {
            if let Some(sender) = sender {
                sender.ask(level, seed);
            }
        });
    };
    // Deals a board the pool handed over, and asks for the one to replace it.
    let deal = move |puzzle: Puzzle| {
        ask(puzzle.difficulty, random_seed());
        game.set(Some(SavedGame::new(puzzle)));
    };
    if let Some(url) = worker {
        let started = Worker::start(url, move |news| match news {
            News::Ready => {
                // The board being waited for comes first.
                let waiting = pool.with_untracked(Pool::wanted);
                let mut levels = LEVELS;
                levels.sort_by_key(|&level| Some(level) != waiting);
                for level in levels {
                    let chosen = fresh && level == difficulty;
                    ask(level, if chosen { seed } else { random_seed() });
                }
            }
            News::Board(puzzle) => {
                if let Some(Some(puzzle)) = pool.try_update(|pool| pool.arrived(puzzle)) {
                    deal(puzzle);
                }
            }
            News::Failed => failed.set(true),
        });
        failed.set(started.is_none());
        sender.set_value(started);
    }
    let choose = move |level| {
        if worker.is_none() {
            game.set(deal_here(random_seed(), level));
        } else if let Some(Some(puzzle)) = pool.try_update(|pool| pool.take(level)) {
            deal(puzzle);
        }
    };
    let current = move || {
        game.with(|game| {
            game.as_ref()
                .map(|game| (game.puzzle.seed, game.puzzle.difficulty))
        })
    };

    view! {
        <main>
            <header>
                <div>
                    <h1>"Boneyard"</h1>
                    <p class="lede">"Every bone has a place."</p>
                </div>
                <Ornament/>
            </header>
            <div class="bar">
                <div class="levels" role="group" aria-label="New board">
                    {LEVELS
                        .map(|level| {
                            view! {
                                <button
                                    type="button"
                                    aria-pressed=move || {
                                        current().is_some_and(|(_, now)| now == level).to_string()
                                    }
                                    on:click=move |_| choose(level)
                                >
                                    {name(level)}
                                </button>
                            }
                        })}
                </div>
                <p class="readout seed">
                    {move || current().map(|(seed, _)| format!("seed {seed}"))}
                </p>
            </div>
            <p class="readout dealing" role="status">
                {move || {
                    pool.with(Pool::wanted)
                        .filter(|_| !failed.get())
                        .map(|level| {
                            let article = if level == Difficulty::Easy { "an" } else { "a" };
                            format!("Dealing {article} {} board…", name(level))
                        })
                }}
            </p>
            {move || {
                failed
                    .get()
                    .then(|| {
                        view! {
                            <p role="alert">"No new board can be dealt. Reload the page."</p>
                        }
                    })
            }}
            {move || game.get().map(|saved| view! { <PlayTable saved/> })}
            <dl class="key">
                <div><dt>"7"</dt><dd>"Adds up to 7"</dd></div>
                <div><dt>">7"</dt><dd>"More than 7"</dd></div>
                <div><dt>"<7"</dt><dd>"Less than 7"</dd></div>
                <div><dt>"="</dt><dd>"Every half matches"</dd></div>
                <div><dt>"≠"</dt><dd>"Every half differs"</dd></div>
            </dl>
            <footer class="readout">"engine " {engine::version()}</footer>
        </main>
    }
}

/// Generates a board without a worker.
fn deal_here(seed: u64, difficulty: Difficulty) -> Option<SavedGame> {
    // The current generator version always builds.
    generate(seed, difficulty, GENERATOR_VERSION)
        .ok()
        .map(SavedGame::new)
}

/// A moon with an eye in it, floating over a doorway.
#[component]
fn Ornament() -> impl IntoView {
    view! {
        <svg class="ornament" viewBox="0 0 160 90" aria-hidden="true">
            <path class="door" d="M98 88V42a22 22 0 0 1 44 0v46"/>
            <circle class="moon" cx="52" cy="40" r="32"/>
            <path class="lid" d="M32 40q20-19 40 0q-20 19-40 0z"/>
            <circle class="iris" cx="52" cy="40" r="7"/>
            <path class="guide" d="M4 88h152M52 76v12M120 4v12"/>
        </svg>
    }
}
