//! The page: a choice of size or the Catacombs, and what was chosen.

use engine::{Difficulty, SavedGame};
use leptos::prelude::*;
use leptos::web_sys::js_sys::Math;

use crate::deal::{LEVELS, News, Pool, Worker, catacombs, name, new_game, world_game};
use crate::map::{self, Map};
use crate::store;
use crate::story::Story;
use crate::table::PlayTable;

/// The engine takes no randomness of its own, so the page supplies each seed.
pub fn random_seed() -> u64 {
    u64::from((Math::random() * f64::from(u32::MAX)) as u32)
}

/// What the page shows below its header.
#[derive(Clone)]
enum Screen {
    /// A board of a size chosen at random. `None` until one is dealt.
    Random(Option<Box<SavedGame>>),
    Map,
    /// A board of the world. `None` until it is built.
    World(String, Option<Box<SavedGame>>),
}

/// The seed and difficulty choose the first random board, unless the player
/// left off somewhere. `worker` is the script that generates boards; without
/// one the page generates them itself.
#[component]
pub fn App(
    seed: u64,
    difficulty: Difficulty,
    #[prop(optional)] worker: Option<&'static str>,
) -> impl IntoView {
    let world = StoredValue::new(catacombs());
    let progress = RwSignal::new(store::progress());
    let screen = RwSignal::new(Screen::Map);
    let pool = RwSignal::new(Pool::default());
    let failed = RwSignal::new(false);
    let sender = StoredValue::new_local(None::<Worker>);
    // Whether the next random board asked for should use `seed`.
    let fresh = StoredValue::new(false);
    // The bone dominoes are worn only once the boss has earned them.
    let chosen_set = RwSignal::new(store::bone_set());
    let earned =
        Memo::new(move |_| world.with_value(|world| progress.with(|p| world.reward_earned(p))));
    let wearing = move || earned.get() && chosen_set.get();
    let switch_set = move || {
        chosen_set.update(|on| *on = !*on);
        store::save_bone_set(chosen_set.get_untracked());
    };

    let ask = move |level, seed| {
        sender.with_value(|sender| {
            if let Some(sender) = sender {
                sender.ask(level, seed);
            }
        });
    };
    // Deals a board the pool handed over, and asks for the one to replace it.
    let deal = move |board: SavedGame| {
        ask(board.puzzle.difficulty, random_seed());
        screen.set(Screen::Random(Some(Box::new(board))));
    };
    let show_map = move || {
        pool.update(Pool::leave);
        store::save_place("map");
        screen.set(Screen::Map);
    };
    // Opens a board of the world, if the player has got that far.
    let open = move |id: String| {
        let open = world.with_value(|world| progress.with_untracked(|p| world.is_open(&id, p)));
        if !open {
            return;
        }
        pool.update(Pool::leave);
        store::save_place(&id);
        // A save from before the world file changed is not this board.
        let mut saved = store::load(&store::world_board(&id)).filter(|saved| {
            world.with_value(|world| world.board(&id).is_some_and(|b| b.made(&saved.puzzle)))
        });
        if saved.is_none() {
            if worker.is_none() {
                saved = world_game(&id);
            } else {
                sender.with_value(|sender| {
                    if let Some(sender) = sender {
                        sender.ask_world(&id);
                    }
                });
            }
        }
        screen.set(Screen::World(id, saved.map(Box::new)));
    };

    let place = store::place();
    if place.is_empty() {
        let restored = store::load(store::GAME);
        fresh.set_value(restored.is_none());
        let first = restored.or_else(|| match worker {
            Some(_) => {
                // Nothing is ready yet, so this waits for the worker.
                pool.update(|pool| {
                    pool.take(difficulty);
                });
                None
            }
            None => new_game(difficulty, seed),
        });
        screen.set(Screen::Random(first.map(Box::new)));
    }

    if let Some(url) = worker {
        let started = Worker::start(url, move |news| match news {
            News::Ready => {
                // The board being waited for comes first. Anything asked for
                // before now was lost.
                if let Screen::World(id, None) = screen.get_untracked() {
                    sender.with_value(|sender| {
                        if let Some(sender) = sender {
                            sender.ask_world(&id);
                        }
                    });
                }
                let waiting = pool.with_untracked(Pool::wanted);
                let mut levels = LEVELS;
                levels.sort_by_key(|&level| Some(level) != waiting);
                for level in levels {
                    let chosen = fresh.get_value() && level == difficulty;
                    ask(level, if chosen { seed } else { random_seed() });
                }
            }
            News::Board(board) => {
                if let Some(Some(board)) = pool.try_update(|pool| pool.arrived(*board)) {
                    deal(board);
                }
            }
            News::World(id, board) => {
                let waiting =
                    screen.with_untracked(|s| matches!(s, Screen::World(now, None) if *now == id));
                if waiting {
                    screen.set(Screen::World(id, Some(board)));
                }
            }
            News::Failed => failed.set(true),
        });
        failed.set(started.is_none());
        sender.set_value(started);
    }
    match place.as_str() {
        "" | "map" => {}
        id => {
            open(id.to_string());
        }
    }

    let choose = move |level| {
        store::save_place("");
        if worker.is_none() {
            screen.set(Screen::Random(new_game(level, random_seed()).map(Box::new)));
        } else if let Some(Some(board)) = pool.try_update(|pool| pool.take(level)) {
            deal(board);
        } else if !screen.with_untracked(|s| matches!(s, Screen::Random(_))) {
            // The last random board is shown while the new one is made.
            let last = store::load(store::GAME).map(Box::new);
            screen.set(Screen::Random(last));
        }
    };
    let solved = move |id: String| {
        // Read again, in case another tab has got further.
        let mut next = store::progress();
        if world.with_value(|world| next.record(world, &id)) {
            store::save_progress(&next);
        }
        progress.set(next);
    };
    let current = move || {
        screen.with(|screen| match screen {
            Screen::Random(Some(game)) => Some((game.puzzle.seed, game.puzzle.difficulty)),
            _ => None,
        })
    };
    let adventuring = move || screen.with(|s| !matches!(s, Screen::Random(_)));
    let heading = move || {
        screen.with(|screen| match screen {
            Screen::Random(_) => current().map(|(seed, _)| format!("seed {seed}")),
            Screen::Map => None,
            Screen::World(id, _) => {
                Some(world.with_value(|world| format!("{}: {}", world.name, map::title(world, id))))
            }
        })
    };
    let dealing = move || {
        if failed.get() {
            return None;
        }
        if screen.with(|s| matches!(s, Screen::World(_, None))) {
            return Some("Dealing the board…".to_string());
        }
        pool.with(Pool::wanted).map(|level| {
            let article = if level == Difficulty::Easy { "an" } else { "a" };
            format!("Dealing {article} {} board…", name(level))
        })
    };
    let table = move || match screen.get() {
        Screen::Random(Some(saved)) => {
            let kept_as = store::GAME.to_string();
            let on_solved = Callback::new(|()| {});
            view! { <PlayTable saved=*saved kept_as on_solved/> }.into_any()
        }
        Screen::Random(None) => ().into_any(),
        Screen::Map => view! {
            <Map world progress on_open=Callback::new(open)/>
        }
        .into_any(),
        Screen::World(id, saved) => {
            let table = saved.map(|saved| {
                let kept_as = store::world_board(&id);
                let story = world.with_value(|world| Story::of(world, &id));
                let on_solved = Callback::new(move |()| solved(id.clone()));
                view! { <PlayTable saved=*saved kept_as on_solved story/> }
            });
            view! {
                <div class="back">
                    <button type="button" class="to-map" on:click=move |_| show_map()>
                        "Back to the map"
                    </button>
                </div>
                {table}
            }
            .into_any()
        }
    };

    view! {
        <main class:bone-set=wearing>
            <header>
                <div>
                    <h1>"Boneyard"</h1>
                    <p class="lede">"Every bone has a place."</p>
                </div>
                <Ornament/>
            </header>
            <div class="bar">
                <div class="modes">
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
                    <button
                        type="button"
                        class="adventure"
                        aria-pressed=move || adventuring().to_string()
                        on:click=move |_| show_map()
                    >
                        "Catacombs"
                    </button>
                    {move || {
                        earned
                            .get()
                            .then(|| {
                                view! {
                                    <button
                                        type="button"
                                        class="set"
                                        aria-pressed=move || chosen_set.get().to_string()
                                        on:click=move |_| switch_set()
                                    >
                                        "Bone set"
                                    </button>
                                }
                            })
                    }}
                </div>
                <p class="readout seed">{heading}</p>
            </div>
            <p class="readout dealing" role="status">{dealing}</p>
            {move || {
                failed
                    .get()
                    .then(|| {
                        view! {
                            <p role="alert">"No new board can be dealt. Reload the page."</p>
                        }
                    })
            }}
            {table}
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
