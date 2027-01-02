//! The page: a choice of size, the Catacombs, a run, or a room shared with a
//! friend, and what was chosen.

use engine::{Difficulty, Puzzle, RUN_BOARDS, Run, SavedGame, SavedRun};
use leptos::prelude::*;
use leptos::web_sys::js_sys::Math;

use crate::deal::{
    LEVELS, News, Pool, Worker, catacombs, name, new_game, room_board, run_board, run_request,
    world_game,
};
use crate::focus;
use crate::lobby::{Link, Lobby};
use crate::map::{self, Map};
use crate::net;
use crate::run_start::RunStart;
use crate::store;
use crate::story::Story;
use crate::table::{Play, PlayTable, RunActions};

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
    /// A run's current board, or `None` where a run is started.
    Run(Option<Box<SavedRun>>),
    /// The room or ghost shared with a friend, or `None` where a room is
    /// opened.
    Friends(Option<Link>),
}

/// A run's board that has been asked for.
#[derive(Clone)]
struct Pending {
    version: u32,
    seed: u64,
    /// The run it follows, or `None` for a new run's first board.
    run: Option<Box<Run>>,
}

impl Pending {
    fn number(&self) -> u32 {
        self.run.as_ref().map_or(1, |run| run.board_number() + 1)
    }

    fn request(&self) -> String {
        run_request(self.version, self.seed, self.number())
    }
}

/// Where the deployed room service answers.
const ROOMS: &str = "/api/rooms";

/// The seed and difficulty choose the first random board, unless the player
/// left off somewhere or followed a link to a room or a ghost. `worker` is the script that
/// generates boards; without one the page generates them itself.
#[component]
pub fn App(
    seed: u64,
    difficulty: Difficulty,
    #[prop(optional)] worker: Option<&'static str>,
    /// How many boards a new run has. Tests play short ones.
    #[prop(default = RUN_BOARDS)]
    run_length: u32,
    /// Where rooms are served. Tests use a server of their own.
    #[prop(default = ROOMS)]
    api: &'static str,
    /// The room a link led to.
    #[prop(optional_no_strip)]
    room: Option<String>,
    /// The ghost a link led to.
    #[prop(optional_no_strip)]
    ghost: Option<String>,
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
    // The board a room is waiting for, and the last one built.
    let room_wanted = StoredValue::new(None::<String>);
    let room_dealt = RwSignal::new(None::<(String, Puzzle)>);
    let lay_room = move |request: String, board: Option<SavedGame>| {
        room_wanted.set_value(None);
        match board {
            Some(board) => room_dealt.set(Some((request, board.puzzle))),
            None => failed.set(true),
        }
    };
    let deal_room = Callback::new(move |request: String| {
        if worker.is_none() {
            let board = room_board(&request);
            lay_room(request, board);
            return;
        }
        room_wanted.set_value(Some(request.clone()));
        sender.with_value(|sender| {
            if let Some(sender) = sender {
                sender.ask_for(&request);
            }
        });
    });
    let pending = RwSignal::new(None::<Pending>);
    // Puts the board a run was waiting for on the table.
    let lay = move |wanted: Pending, board: Option<SavedGame>| {
        pending.set(None);
        let next = board.and_then(|board| {
            let game = board.history.game().clone();
            let run = match wanted.run {
                Some(mut run) => {
                    run.next_board(game).ok()?;
                    *run
                }
                None => Run::short(wanted.seed, game, run_length),
            };
            Some(SavedRun {
                run,
                puzzle: board.puzzle,
                started: false,
                elapsed_ms: 0,
            })
        });
        match next {
            Some(next) => screen.set(Screen::Run(Some(Box::new(next)))),
            None => failed.set(true),
        }
    };
    let want = move |wanted: Pending| {
        if worker.is_none() {
            let board = run_board(wanted.version, wanted.seed, wanted.number());
            lay(wanted, board);
            return;
        }
        let request = wanted.request();
        pending.set(Some(wanted));
        sender.with_value(|sender| {
            if let Some(sender) = sender {
                sender.ask_for(&request);
            }
        });
    };
    // Asks for the board after a solved one, once its power has been taken.
    let follow = move |run: Run, version: u32| {
        let solved = run.game().is_solved() && run.offer().is_none();
        if solved && run.end().is_none() {
            want(Pending {
                version,
                seed: run.seed(),
                run: Some(Box::new(run)),
            });
        }
    };
    // Goes to a run: the one left off, or where one is started.
    let show_run = move |saved: Option<SavedRun>| {
        pool.update(Pool::leave);
        pending.set(None);
        store::save_place("run");
        net::show_in_address(None);
        let next = saved
            .as_ref()
            .map(|saved| (saved.run.clone(), saved.puzzle.generator_version));
        screen.set(Screen::Run(saved.map(Box::new)));
        if let Some((run, version)) = next {
            follow(run, version);
        }
    };

    // Deals a board the pool handed over, and asks for the one to replace it.
    let deal = move |board: SavedGame| {
        ask(board.puzzle.difficulty, random_seed());
        screen.set(Screen::Random(Some(Box::new(board))));
    };
    let show_map = move || {
        pool.update(Pool::leave);
        pending.set(None);
        store::save_place("map");
        net::show_in_address(None);
        screen.set(Screen::Map);
    };
    // Opens a board of the world, if the player has got that far.
    let open = move |id: String| {
        let open = world.with_value(|world| progress.with_untracked(|p| world.is_open(&id, p)));
        if !open {
            return;
        }
        pool.update(Pool::leave);
        pending.set(None);
        store::save_place(&id);
        net::show_in_address(None);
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

    // Goes to a room, or to where one is opened.
    let show_friends = move |link: Option<Link>| {
        pool.update(Pool::leave);
        pending.set(None);
        store::save_place("friend");
        screen.set(Screen::Friends(link));
    };

    let linked = (room.map(Link::Room)).or_else(|| ghost.map(Link::Ghost));
    let place = match linked {
        Some(_) => "friend".to_string(),
        None => store::place(),
    };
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
                if let Some(wanted) = pending.get_untracked() {
                    sender.with_value(|sender| {
                        if let Some(sender) = sender {
                            sender.ask_for(&wanted.request());
                        }
                    });
                }
                if let Some(request) = room_wanted.get_value() {
                    sender.with_value(|sender| {
                        if let Some(sender) = sender {
                            sender.ask_for(&request);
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
            News::Run(request, board) => {
                let wanted = pending.get_untracked().filter(|p| p.request() == request);
                if let Some(wanted) = wanted {
                    lay(wanted, Some(*board));
                }
            }
            News::Room(request, board) => {
                if room_wanted.get_value().as_ref() == Some(&request) {
                    lay_room(request, Some(*board));
                }
            }
            News::Failed => failed.set(true),
        });
        failed.set(started.is_none());
        sender.set_value(started);
    }
    match place.as_str() {
        "" | "map" => {}
        "run" => show_run(store::run()),
        "friend" => show_friends(linked.or_else(|| store::room().map(Link::Room))),
        id => {
            open(id.to_string());
        }
    }

    let choose = move |level| {
        store::save_place("");
        net::show_in_address(None);
        pending.set(None);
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
    let adventuring = move || screen.with(|s| matches!(s, Screen::Map | Screen::World(..)));
    let together = move || screen.with(|s| matches!(s, Screen::Friends(_)));
    let running = move || screen.with(|s| matches!(s, Screen::Run(_)));
    let heading = move || {
        screen.with(|screen| match screen {
            Screen::Random(_) => current().map(|(seed, _)| format!("seed {seed}")),
            // The room shows its own.
            Screen::Map | Screen::Friends(_) => None,
            Screen::World(id, _) => {
                Some(world.with_value(|world| format!("{}: {}", world.name, map::title(world, id))))
            }
            Screen::Run(saved) => saved.as_ref().map(|saved| {
                let run = &saved.run;
                format!("Run: board {} of {}", run.board_number(), run.length())
            }),
        })
    };
    let dealing = move || {
        if failed.get() {
            return None;
        }
        if screen.with(|s| matches!(s, Screen::World(_, None))) {
            return Some("Dealing the board…".to_string());
        }
        if let Some(number) = pending.with(|p| p.as_ref().map(Pending::number)) {
            return Some(format!("Dealing board {number} of the run…"));
        }
        pool.with(Pool::wanted).map(|level| {
            let article = if level == Difficulty::Easy { "an" } else { "a" };
            format!("Dealing {article} {} board…", name(level))
        })
    };
    let table = move || match screen.get() {
        Screen::Random(Some(saved)) => {
            let kept_as = store::GAME.to_string();
            let SavedGame {
                puzzle,
                history,
                started,
                elapsed_ms,
            } = *saved;
            let play = Play::Free(history);
            view! { <PlayTable puzzle play started elapsed_ms kept_as/> }.into_any()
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
                let SavedGame {
                    puzzle,
                    history,
                    started,
                    elapsed_ms,
                } = *saved;
                let play = Play::Free(history);
                view! {
                    <PlayTable puzzle play started elapsed_ms kept_as on_solved story/>
                }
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
        Screen::Run(None) => {
            let on_start = Callback::new(move |(version, seed)| {
                want(Pending {
                    version,
                    seed,
                    run: None,
                });
            });
            view! { <RunStart on_start length=run_length/> }.into_any()
        }
        Screen::Run(Some(saved)) => {
            let SavedRun {
                run,
                puzzle,
                started,
                elapsed_ms,
            } = *saved;
            let version = puzzle.generator_version;
            let actions = RunActions {
                on_next: Callback::new(move |run| follow(run, version)),
                on_new: Callback::new(move |()| screen.set(Screen::Run(None))),
            };
            let play = Play::Run(Box::new(run));
            view! { <PlayTable puzzle play started elapsed_ms run=actions/> }.into_any()
        }
        Screen::Friends(link) => {
            let on_leave = Callback::new(move |()| show_friends(None));
            view! { <Lobby api link deal=deal_room dealt=room_dealt on_leave/> }.into_any()
        }
    };

    // The part below the header, which takes the focus when the button that
    // had it is gone.
    let area = NodeRef::<leptos::html::Div>::new();
    let find = move || area.try_get_untracked().flatten().map(Into::into);
    // Nothing is moved before the player has pressed something.
    let pressed = StoredValue::new(false);
    let keep = move || {
        if pressed.try_get_value() == Some(true) {
            focus::keep(find);
        }
    };
    // Some screens change only once the worker has answered.
    Effect::new(move || {
        screen.track();
        keep();
    });

    view! {
        <main
            class:bone-set=wearing
            on:click=move |_| {
                pressed.set_value(true);
                keep();
            }
        >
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
                    <button
                        type="button"
                        class="run-mode"
                        aria-pressed=move || running().to_string()
                        on:click=move |_| {
                            show_run(store::run().filter(|saved| saved.run.end().is_none()));
                        }
                    >
                        "Run"
                    </button>
                    <button
                        type="button"
                        class="friend"
                        aria-pressed=move || together().to_string()
                        on:click=move |_| {
                            if !together() {
                                show_friends(store::room().map(Link::Room));
                            }
                        }
                    >
                        "With a friend"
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
            <div class="area" tabindex="-1" node_ref=area>
                {table}
            </div>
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
