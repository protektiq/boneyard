//! The board and tray, and moving dominoes between them by pointer or key.

use std::time::Duration;

use engine::{
    Cell, Direction, Domino, Game, History, Ping, Pinged, Power, Puzzle, RegionStatus, SavedGame,
    SavedRun, owner,
};
use leptos::ev::{KeyboardEvent, MouseEvent, PointerEvent};
use leptos::prelude::*;
use leptos::wasm_bindgen::JsCast;
use leptos::wasm_bindgen::closure::Closure;
use leptos::web_sys::js_sys::{Date, Function, Reflect};
use leptos::web_sys::{Element, HtmlElement};

mod coop;
mod hinting;
mod play;
mod run;

pub use play::Play;
pub use run::RunActions;

/// A board held by a room: shared with a friend, or raced against one.
#[derive(Clone, Copy)]
pub struct Shared {
    /// The game as the room has it, with this player's unanswered moves.
    pub game: RwSignal<Option<Game>>,
    /// This player's seat.
    pub seat: usize,
    /// The seated players' nicknames, in seat order.
    pub names: RwSignal<Vec<String>>,
    /// Each seat's latest ping.
    pub pings: RwSignal<Vec<Pinged>>,
    /// Told each move this player makes.
    pub on_move: Callback<engine::Move>,
    /// Told each ping this player sends.
    pub on_ping: Callback<Ping>,
    /// Given in a race, where the board is this player's alone, and true once
    /// the race is won.
    pub race: Option<Signal<bool>>,
}

impl Shared {
    /// Whether two players share this one board.
    fn together(self) -> bool {
        self.race.is_none()
    }
}

use coop::{PingBar, PingMark, PingTargets, Pointing};
use hinting::{HintButton, HintPanel, Shown};
use play::{Made, Move};
use run::{Choice, Outcome, Powers, RunBar};

use crate::clock::{self, Clock};
use crate::draw;
use crate::play::{aim, arrow_target, covered};
use crate::store;
use crate::story::{Afterword, Story};

/// The stylesheet's class for each region color.
const TONE_CLASSES: [&str; draw::TONES] = [
    "tone-0", "tone-1", "tone-2", "tone-3", "tone-4", "tone-5", "tone-6",
];

/// How far, in pixels, a pointer travels before a press becomes a drag.
const SLOP: f64 = 6.0;

/// Where an element is on screen, in pixels.
#[derive(Clone, Copy)]
struct Bounds {
    left: f64,
    top: f64,
    width: f64,
    height: f64,
}

/// Leptos does not turn on the `web-sys` type for this, so it is read by name.
fn bounds(element: &Element) -> Option<Bounds> {
    let method = Reflect::get(element, &"getBoundingClientRect".into()).ok()?;
    let rect = method.dyn_into::<Function>().ok()?.call0(element).ok()?;
    let read = |name: &str| Reflect::get(&rect, &name.into()).ok()?.as_f64();
    Some(Bounds {
        left: read("left")?,
        top: read("top")?,
        width: read("width")?,
        height: read("height")?,
    })
}

/// A domino being held by a pointer.
#[derive(Clone, Copy)]
struct Drag {
    index: usize,
    pointer: i32,
    start: (f64, f64),
    now: (f64, f64),
    /// From the pointer to the domino's middle, in cells.
    hold: (f64, f64),
    /// The width of a board cell in pixels.
    cell: f64,
    moved: bool,
    target: Option<Cell>,
    /// Whether the domino is over the board at all.
    over: bool,
}

#[derive(Clone, Copy)]
struct Table {
    /// The storage key a board of its own is kept under. A run has one key.
    slot: StoredValue<String>,
    on_solved: Callback<()>,
    /// Given when the board is shared with a friend.
    shared: Option<Shared>,
    /// The ping that is waiting to be told which cell it is about.
    pointing: RwSignal<Option<Pointing>>,
    puzzle: StoredValue<Puzzle>,
    play: RwSignal<Play>,
    /// The run's power that is waiting to be told what to act on.
    armed: RwSignal<Option<Power>>,
    /// Whether a move has been made, which is what starts the clock.
    started: RwSignal<bool>,
    clock: RwSignal<Clock>,
    /// The time on the clock, as last read.
    elapsed: RwSignal<f64>,
    /// The whole second on the clock when the game was last saved.
    saved_second: StoredValue<u64>,
    drag: RwSignal<Option<Drag>>,
    said: RwSignal<String>,
    /// The hint on show, until the board changes.
    hint: RwSignal<Option<Shown>>,
    root: NodeRef<leptos::html::Div>,
    board: NodeRef<leptos::html::Div>,
    cols: u16,
    rows: u16,
}

impl Table {
    fn button(self, index: usize) -> Option<HtmlElement> {
        let selector = format!("button[data-domino='{index}']");
        // The board may have been left since the move.
        let found = self.root.try_get_untracked()??.query_selector(&selector);
        found.ok()??.dyn_into().ok()
    }

    /// Whether the tab the board is in cannot be seen. Read by name, like
    /// [`bounds`].
    fn hidden(self) -> bool {
        self.root
            .get_untracked()
            .and_then(|root| root.owner_document())
            .and_then(|document| Reflect::get(&document, &"hidden".into()).ok())
            .and_then(|hidden| hidden.as_bool())
            .unwrap_or(false)
    }

    /// Runs the clock only while someone can be playing, and reads it.
    fn sync(self) {
        let over = self.play.with_untracked(Play::over);
        let running = self.started.get_untracked() && !over && !self.hidden();
        let now = Date::now();
        let mut clock = self.clock.get_untracked();
        clock.set_running(running, now);
        self.clock.set(clock);
        self.elapsed.set(clock.elapsed(now));
    }

    /// Writes the game to browser storage.
    fn save(self) {
        let elapsed = self.clock.get_untracked().elapsed(Date::now()) as u64;
        self.saved_second.set_value(elapsed / 1000);
        let puzzle = self.puzzle.get_value();
        let started = self.started.get_untracked();
        match self.play.get_untracked() {
            Play::Free(history) => {
                let game = SavedGame {
                    puzzle,
                    history,
                    started,
                    elapsed_ms: elapsed,
                };
                self.slot.with_value(|slot| store::save(slot, &game));
            }
            Play::Run(run) => store::save_run(&SavedRun {
                run: *run,
                puzzle,
                started,
                elapsed_ms: elapsed,
            }),
            // The room keeps a shared board.
            Play::Shared(_) => {}
        }
    }

    /// Reads the clock, and saves it each time it reaches a new second.
    fn tick(self) {
        self.sync();
        if (self.elapsed.get_untracked() / 1000.0) as u64 != self.saved_second.get_value() {
            self.save();
        }
    }

    /// The rules a move has brought out of the fog, as their tags read them.
    fn uncovered(self, next: &Game) -> String {
        self.play.with_untracked(|play| {
            (next.board().regions().iter().enumerate())
                .filter(|&(number, _)| !play.game().is_revealed(number))
                .filter_map(|(number, region)| {
                    let rule = next.visible_rule(number)?;
                    Some(format!(". Revealed: {}", draw::tag_label(rule, region)))
                })
                .collect()
        })
    }

    /// Makes a move, if the engine allows it. A domino that changes between
    /// tray and board gets a new button, so focus is put back on it.
    fn act(self, index: usize, step: Move) {
        if self.lost() {
            return;
        }
        if !self.mine(index) {
            self.refuse_theirs();
            return;
        }
        let mut next = self.play.get_untracked();
        let Some(made) = next.make(index, step) else {
            return;
        };
        let revealed = self.uncovered(next.game());
        let mut said = label(&next, index) + &revealed;
        match (made, &next) {
            (Made::SpentLift, Play::Run(run)) => {
                said = format!("{said}. A lift spent, {} left", run.lifts());
            }
            (Made::RunOver, _) => said = "No lifts left. The run is over".to_string(),
            _ => {}
        }
        self.said.set(said);
        self.armed.set(None);
        self.hint.set(None);
        self.play.set(next);
        self.started.set(true);
        self.sync();
        self.save();
        self.report();
        if let Some(shared) = self.shared {
            shared.on_move.run(step.of(index));
        }
        leptos::task::spawn_local(async move {
            leptos::task::tick().await;
            if let Some(button) = self.button(index) {
                // Failing to focus is harmless.
                let _ = button.focus();
            }
        });
    }

    /// Whether a race has been won, which leaves the board as it is.
    fn lost(self) -> bool {
        let race = self.shared.and_then(|shared| shared.race);
        race.is_some_and(|over| over.get_untracked())
    }

    fn refuse_theirs(self) {
        let words = untrack(|| format!("That domino is {}'s", self.partner()));
        self.said.set(words);
    }

    /// Shows a shared board as the room now has it.
    fn take_in(self, next: Game) {
        let now = self.play.get_untracked();
        let now = now.game();
        if *now == next {
            return;
        }
        let changed: Vec<usize> = (0..next.dominoes().len())
            .filter(|&index| {
                (now.placement(index), now.facing(index))
                    != (next.placement(index), next.facing(index))
            })
            .collect();
        // A domino moved from under a pointer gets a new button, which would
        // never be told that the pointer lifted.
        if let Some(held) = self.drag.get_untracked()
            && changed.contains(&held.index)
        {
            self.drag.set(None);
        }
        let next = Play::Shared(next);
        if let Some(&index) = changed.first() {
            self.said.set(label(&next, index));
        }
        self.hint.set(None);
        self.play.set(next);
    }

    /// Says so if the board is solved.
    fn report(self) {
        if self.play.with_untracked(|p| p.game().is_solved()) {
            self.on_solved.run(());
        }
    }

    fn undo(self) {
        // Not from under a pointer that is holding a domino.
        let Play::Free(mut next) = self.play.get_untracked() else {
            return;
        };
        if self.drag.get_untracked().is_none() && next.undo() {
            self.said.set("Move undone".to_string());
            self.hint.set(None);
            self.play.set(Play::Free(next));
            self.sync();
            self.save();
        }
    }

    fn reset(self) {
        let Play::Free(mut next) = self.play.get_untracked() else {
            return;
        };
        if self.drag.get_untracked().is_some() || !next.can_reset() {
            return;
        }
        // Reset after solving starts over, clock and all.
        if next.reset() {
            self.started.set(false);
            self.clock.set(Clock::default());
        }
        self.said.set("Every domino is in the tray".to_string());
        self.hint.set(None);
        self.play.set(Play::Free(next));
        self.sync();
        self.save();
    }

    /// Whether the history of a board of its own allows something.
    fn can(self, what: fn(&History) -> bool) -> bool {
        self.play
            .with(|play| matches!(play, Play::Free(history) if what(history)))
    }

    fn solved(self) -> bool {
        self.play.with(|p| p.game().is_solved())
    }

    /// The board's state in words, when there is something to say.
    fn message(self) -> String {
        self.play.with(|play| {
            let game = play.game();
            let statuses = game.statuses();
            if game.is_solved() {
                // Two clocks would disagree, so a room's board has none.
                if self.shared.is_some() {
                    return "Solved. Every region checks out.".to_string();
                }
                let time = clock::text(self.elapsed.get());
                return format!("Solved in {time}. Every region checks out.");
            }
            if statuses.contains(&RegionStatus::Open) {
                return String::new();
            }
            let broken = statuses
                .iter()
                .filter(|&&status| status == RegionStatus::Broken)
                .count();
            let regions = if broken == 1 {
                "region is"
            } else {
                "regions are"
            };
            format!("Board full, but {broken} {regions} off. Check the crossed tags.")
        })
    }

    /// Keeps the clock true: a few times a second, and whenever the tab is
    /// hidden or shown.
    fn watch_clock(self) {
        let every = Duration::from_millis(200);
        if let Ok(interval) = set_interval_with_handle(move || self.tick(), every) {
            on_cleanup(move || interval.clear());
        }
        let listening = StoredValue::new_local(None);
        Effect::new(move || {
            let Some(document) = self.root.get().and_then(|root| root.owner_document()) else {
                return;
            };
            // A restored clock runs from the moment the board is shown.
            self.sync();
            // Closing or reloading a tab hides it first, so this also saves
            // the time on the way out.
            let listener = Closure::<dyn Fn()>::new(move || {
                self.sync();
                self.save();
            });
            let added = document.add_event_listener_with_callback(
                "visibilitychange",
                listener.as_ref().unchecked_ref(),
            );
            if added.is_ok() {
                listening.set_value(Some((document, listener)));
            }
        });
        on_cleanup(move || {
            listening.with_value(|listening| {
                if let Some((document, listener)) = listening {
                    // Failing to remove it is harmless.
                    let _ = document.remove_event_listener_with_callback(
                        "visibilitychange",
                        listener.as_ref().unchecked_ref(),
                    );
                }
            });
        });
    }

    /// The pointer's effect on a held domino.
    fn follow(self, mut held: Drag, now: (f64, f64)) -> Drag {
        held.now = now;
        held.moved |= (now.0 - held.start.0).hypot(now.1 - held.start.1) >= SLOP;
        let Some(board) = self.board.get_untracked() else {
            return held;
        };
        let Some(rect) = bounds(&board) else {
            return held;
        };
        let x = (now.0 - rect.left) / held.cell + held.hold.0;
        let y = (now.1 - rect.top) / held.cell + held.hold.1;
        held.target = self
            .play
            .with_untracked(|p| aim(p.game(), held.index, x, y));
        held.over = (-0.5..=f64::from(self.cols) + 0.5).contains(&x)
            && (-0.5..=f64::from(self.rows) + 0.5).contains(&y);
        held
    }

    fn press(self, index: usize, event: PointerEvent) {
        let over = self.play.with_untracked(Play::over) || self.lost();
        if event.button() != 0 || self.drag.get_untracked().is_some() || over {
            return;
        }
        if !self.mine(index) {
            self.refuse_theirs();
            return;
        }
        let Some(button) = event.target().and_then(|t| t.dyn_into::<Element>().ok()) else {
            return;
        };
        let Some(board) = self.board.get_untracked() else {
            return;
        };
        let (Some(board), Some(rect)) = (bounds(&board), bounds(&button)) else {
            return;
        };
        let cell = board.width / f64::from(self.cols);
        // A domino in the tray is drawn smaller than one on the board.
        let own = rect.width.max(rect.height) / 2.0;
        let placed = self
            .play
            .with_untracked(|p| p.game().placement(index).is_some());
        let scale = if placed { cell } else { own };
        let now = (f64::from(event.client_x()), f64::from(event.client_y()));
        // Without capture, a fast pointer can leave the domino behind.
        let _ = button.set_pointer_capture(event.pointer_id());
        self.drag.set(Some(Drag {
            index,
            pointer: event.pointer_id(),
            start: now,
            now,
            hold: (
                (rect.left + rect.width / 2.0 - now.0) / scale,
                (rect.top + rect.height / 2.0 - now.1) / scale,
            ),
            cell,
            moved: false,
            target: None,
            over: false,
        }));
    }

    fn held_by(self, event: &PointerEvent) -> Option<Drag> {
        let held = self.drag.get_untracked()?;
        (held.pointer == event.pointer_id()).then_some(held)
    }

    fn pointer_move(self, event: PointerEvent) {
        if let Some(held) = self.held_by(&event) {
            let now = (f64::from(event.client_x()), f64::from(event.client_y()));
            self.drag.set(Some(self.follow(held, now)));
        }
    }

    /// Lets go: a click turns the domino, a drop on a free position moves it,
    /// a drop off the board sends it to the tray, and any other drop leaves it.
    fn release(self, event: PointerEvent) {
        let Some(held) = self.held_by(&event) else {
            return;
        };
        let now = (f64::from(event.client_x()), f64::from(event.client_y()));
        let held = self.follow(held, now);
        self.drag.set(None);
        let index = held.index;
        if !held.moved {
            self.act(index, Move::Turn);
        } else if let Some(at) = held.target {
            self.act(index, Move::Place(at));
        } else if !held.over {
            self.act(index, Move::Lift);
        }
    }

    fn cancel(self, event: PointerEvent) {
        if self.held_by(&event).is_some() {
            self.drag.set(None);
        }
    }

    /// Enter and Space arrive as clicks with no count. Pointer clicks have one,
    /// and are handled when the pointer lifts.
    fn click(self, index: usize, event: MouseEvent) {
        if event.detail() == 0 && self.drag.get_untracked().is_none() {
            self.act(index, Move::Turn);
        }
    }

    fn key(self, index: usize, event: KeyboardEvent) {
        let way = match event.key().as_str() {
            "ArrowRight" => Some(Direction::Right),
            "ArrowDown" => Some(Direction::Down),
            "ArrowLeft" => Some(Direction::Left),
            "ArrowUp" => Some(Direction::Up),
            "Delete" | "Backspace" => None,
            _ => return,
        };
        event.prevent_default();
        // A move now would take the button from under the pointer.
        if self.drag.get_untracked().is_some() {
            return;
        }
        match way {
            Some(way) => {
                let target = self
                    .play
                    .with_untracked(|p| arrow_target(p.game(), index, way));
                if let Some(at) = target {
                    self.act(index, Move::Place(at));
                }
            }
            None => self.act(index, Move::Lift),
        }
    }

    /// The cells the held domino would cover if let go now.
    fn landing(self) -> Option<[Cell; 2]> {
        let held = self.drag.get().filter(|held| held.moved)?;
        self.play
            .with(|p| covered(p.game(), held.index, held.target?))
    }
}

fn facing_name(facing: Direction) -> &'static str {
    match facing {
        Direction::Right => "right",
        Direction::Down => "down",
        Direction::Left => "left",
        Direction::Up => "up",
    }
}

fn quarter_turns(facing: Direction) -> u16 {
    match facing {
        Direction::Right => 0,
        Direction::Down => 1,
        Direction::Left => 2,
        Direction::Up => 3,
    }
}

/// A domino and where it is, in words.
fn label(play: &Play, index: usize) -> String {
    let game = play.game();
    let (Some(domino), Some(facing)) = (game.dominoes().get(index), game.facing(index)) else {
        return String::new();
    };
    let place = match game.placement(index) {
        Some(placement) => {
            let at = placement.halves()[0].0;
            format!("row {} column {}", at.row + 1, at.col + 1)
        }
        None => "in the tray".to_string(),
    };
    let second = match facing {
        Direction::Down => "below",
        Direction::Up => "above",
        other => facing_name(other),
    };
    let locked = if play.is_locked(index) {
        ", locked"
    } else {
        ""
    };
    format!(
        "Domino {} and {}, {place}, second half {second}{locked}",
        domino.first(),
        domino.second()
    )
}

/// The board on its sheet of paper, with the tray beside or below it.
#[component]
pub fn PlayTable(
    /// The board as it was dealt.
    puzzle: Puzzle,
    play: Play,
    /// Whether a move has been made on this board.
    started: bool,
    elapsed_ms: u64,
    /// The storage key a board of its own is kept under.
    #[prop(optional)]
    kept_as: String,
    /// Called when the board is solved, and when a solved board is shown.
    #[prop(optional)]
    on_solved: Option<Callback<()>>,
    /// Told while the board is solved.
    #[prop(optional)]
    story: Option<Story>,
    /// Given when the board is one of a run's.
    #[prop(optional)]
    run: Option<RunActions>,
    /// Given when the board is shared with a friend.
    #[prop(optional)]
    shared: Option<Shared>,
) -> impl IntoView {
    let game = play.game();
    let board = game.board().clone();
    let count = game.dominoes().len();
    let cells = || board.regions().iter().flat_map(|region| &region.cells);
    let rows = cells()
        .map(|cell| u16::from(cell.row) + 1)
        .max()
        .unwrap_or(0);
    let cols = cells()
        .map(|cell| u16::from(cell.col) + 1)
        .max()
        .unwrap_or(0);
    let tones = draw::tones(&board);
    let table = Table {
        slot: StoredValue::new(kept_as),
        on_solved: on_solved.unwrap_or_else(|| Callback::new(|()| {})),
        shared,
        pointing: RwSignal::new(None),
        puzzle: StoredValue::new(puzzle),
        play: RwSignal::new(play),
        armed: RwSignal::new(None),
        started: RwSignal::new(started),
        clock: RwSignal::new(Clock::resumed(elapsed_ms as f64)),
        elapsed: RwSignal::new(elapsed_ms as f64),
        saved_second: StoredValue::new(elapsed_ms / 1000),
        drag: RwSignal::new(None),
        said: RwSignal::new(String::new()),
        hint: RwSignal::new(None),
        root: NodeRef::new(),
        board: NodeRef::new(),
        cols,
        rows,
    };
    // A new board is kept at once, so a reload brings back this one.
    table.save();
    // The page may have closed between the last move and noting it.
    table.report();
    table.watch_clock();
    if let Some(shared) = shared {
        Effect::new(move || {
            if let Some(next) = shared.game.get() {
                table.take_in(next);
            }
        });
    }
    // Leaving for another board keeps the time up to now.
    on_cleanup(move || {
        table.sync();
        table.save();
    });
    let statuses = Memo::new(move |_| table.play.with(|p| p.game().statuses()));

    // Whether each region's rule shows, and whether it was fogged when the
    // board was shown, so that lifting the fog can be seen.
    let revealed: Vec<(Memo<bool>, bool)> = (0..board.regions().len())
        .map(|number| {
            let now = Memo::new(move |_| table.play.with(|p| p.game().is_revealed(number)));
            (now, !now.get_untracked())
        })
        .collect();
    let squares = board
        .regions()
        .iter()
        .zip(&tones)
        .zip(&revealed)
        .flat_map(|((region, &tone), &(revealed, was_fogged))| {
            let tone = region.rule.map(|_| TONE_CLASSES[tone]);
            region.cells.iter().map(move |&cell| {
                let landing = move || table.landing().is_some_and(|on| on.contains(&cell));
                let mark = move || {
                    let (x, y) = (u32::from(cell.col) * 100 + 7, u32::from(cell.row) * 100 + 7);
                    table.mark(cell).map(|class| {
                        view! { <rect class=class x=x y=y width="86" height="86"/> }
                    })
                };
                let (x, y) = (u32::from(cell.col) * 100, u32::from(cell.row) * 100);
                let mist = move || {
                    (was_fogged && revealed.get())
                        .then(|| view! { <rect class="mist" x=x y=y width="100" height="100"/> })
                };
                let class = move || {
                    let mut class = "cell".to_string();
                    let state = if revealed.get() { tone } else { Some("fogged") };
                    for word in state.into_iter().chain(landing().then_some("landing")) {
                        class = class + " " + word;
                    }
                    class
                };
                view! {
                    <rect
                        class=class
                        data-row=cell.row
                        data-col=cell.col
                        x=x
                        y=y
                        width="100"
                        height="100"
                    />
                    {mist}
                    {mark}
                }
            })
        })
        .collect_view();
    let outlines = board
        .regions()
        .iter()
        .flat_map(draw::outline)
        .map(|line| {
            let [x1, y1, x2, y2] = line.map(|at| u32::from(at) * 100);
            view! { <line x1=x1 y1=y1 x2=x2 y2=y2/> }
        })
        .collect_view();
    // A tag hangs on the bottom right corner of its region's last cell. A
    // fogged region has none, only a note for screen readers that it is there.
    let tags = board
        .regions()
        .iter()
        .zip(&tones)
        .zip(&revealed)
        .enumerate()
        .map(|(number, ((region, &tone), &(revealed, _)))| {
            let region = StoredValue::new(region.clone());
            // A run's relax power changes a rule in place.
            let rule = Memo::new(move |_| table.play.with(|p| p.game().visible_rule(number)));
            move || {
                if !revealed.get() {
                    let words = region.with_value(draw::fog_label);
                    return view! { <span class="said" role="img" aria-label=words></span> }
                        .into_any();
                }
                let last = region.with_value(|region| region.cells.iter().max().copied());
                let (Some(rule), Some(last)) = (rule.get(), last) else {
                    return ().into_any();
                };
                let words = region.with_value(|region| draw::tag_label(rule, region));
                let at = format!(
                    "--x:{};--y:{}",
                    u16::from(last.col) + 1,
                    u16::from(last.row) + 1
                );
                let status = move || statuses.with(|all| all[number]);
                view! {
                    <span
                        class=format!("tag {}", TONE_CLASSES[tone])
                        class:met=move || status() == RegionStatus::Met
                        class:broken=move || status() == RegionStatus::Broken
                        style=at
                        role="img"
                        aria-label=move || format!("{words}{}", draw::status_words(status()))
                    >
                        {move || view! { <Mark status=status()/> }}
                        {draw::tag_text(rule)}
                    </span>
                }
                .into_any()
            }
        })
        .collect_view();

    // While a power waits for a region, a button over each one it can act on.
    let targets = board
        .regions()
        .iter()
        .enumerate()
        .map(|(number, region)| {
            let region = StoredValue::new(region.clone());
            move || {
                let power = table.armed.get()?;
                if !table.can_target(power, number) {
                    return None;
                }
                let last = region.with_value(|region| region.cells.iter().max().copied())?;
                let at = format!(
                    "--x:{};--y:{}",
                    u16::from(last.col) + 1,
                    u16::from(last.row) + 1
                );
                let rule = table.play.with(|p| p.game().visible_rule(number));
                let (words, mark) = region.with_value(|region| match rule {
                    Some(rule) => (format!("Relax: {}", draw::tag_label(rule, region)), ""),
                    None => (format!("Reveal: {}", draw::fog_label(region)), "?"),
                });
                Some(view! {
                    <button
                        type="button"
                        class="target"
                        style=at
                        aria-label=words
                        on:click=move |_| table.target(power, number)
                    >
                        {mark}
                    </button>
                })
            }
        })
        .collect_view();

    // Each domino has a button on the board or in its own place in the tray.
    // The memo keeps that button while the domino moves about on one of them.
    let placed: Vec<Memo<bool>> = (0..count)
        .map(|index| Memo::new(move |_| table.play.with(|p| p.game().placement(index).is_some())))
        .collect();
    let on_board = placed
        .iter()
        .enumerate()
        .map(|(index, &placed)| move || placed.get().then(|| view! { <Piece table index/> }))
        .collect_view();
    // A shared tray is split, with this player's dominoes first.
    let slots = |wanted: Option<usize>| {
        placed
            .iter()
            .enumerate()
            .filter(|&(index, _)| wanted.is_none_or(|seat| owner(index) == seat))
            .map(|(index, &placed)| {
                view! { <li>{move || (!placed.get()).then(|| view! { <Piece table index/> })}</li> }
            })
            .collect_view()
    };
    let tray = match shared.filter(|shared| shared.together()) {
        None => view! {
            <h2>"The tray"</h2>
            <ul>{slots(None)}</ul>
        }
        .into_any(),
        Some(shared) => view! {
            <h2>"Your bones"</h2>
            <ul class="mine">{slots(Some(shared.seat))}</ul>
            <h2>{move || format!("{}'s bones", table.partner())}</h2>
            <ul class="theirs">{slots(Some((shared.seat + 1) % engine::SEATS))}</ul>
        }
        .into_any(),
    };
    let points: Vec<Cell> = cells().copied().collect();

    view! {
        <div class="controls">
            {shared
                .is_none()
                .then(|| {
                    view! {
                        <p class="readout timer" role="timer" aria-label="Elapsed time">
                            {move || clock::text(table.elapsed.get())}
                        </p>
                    }
                })}
            {match run {
                Some(_) => view! { <RunBar table/> }.into_any(),
                // Neither player can take back the other's moves at a stroke.
                None if shared.is_some() => ().into_any(),
                None => {
                    // Marked rather than disabled, so a button keeps focus
                    // when it has nothing left to do.
                    view! {
                        <button
                            type="button"
                            class="undo"
                            aria-disabled=move || (!table.can(History::can_undo)).to_string()
                            on:click=move |_| table.undo()
                        >
                            "Undo"
                        </button>
                        <button
                            type="button"
                            class="reset"
                            aria-disabled=move || (!table.can(History::can_reset)).to_string()
                            on:click=move |_| table.reset()
                        >
                            "Reset"
                        </button>
                    }
                        .into_any()
                }
            }}
            // A hint would solve a race for whoever pressed it most.
            {shared
                .is_none_or(Shared::together)
                .then(|| view! { <HintButton table in_run=run.is_some()/> })}
        </div>
        {shared.is_some_and(Shared::together).then(|| view! { <PingBar table/> })}
        <HintPanel table/>
        <p class="message" class:solved=move || table.solved() role="status">
            {move || table.message()}
        </p>
        <div role="status">
            {move || {
                story
                    .clone()
                    .filter(|_| table.solved())
                    .map(|story| view! { <Afterword story/> })
            }}
        </div>
        {run
            .map(|actions| {
                view! {
                    <Choice table on_next=actions.on_next/>
                    <Outcome table on_new=actions.on_new/>
                    <Powers table/>
                }
            })}
        <div class="table" class:solved=move || table.solved() node_ref=table.root>
            <section class="sheet" aria-label="Board">
                <div
                    class="board"
                    node_ref=table.board
                    style=format!("--cols:{cols};--rows:{rows}")
                >
                    <svg viewBox=format!("0 0 {} {}", cols * 100, rows * 100) aria-hidden="true">
                        <Fogbank/>
                        {squares}
                        <g class="outline">{outlines}</g>
                    </svg>
                    {on_board}
                    <PingMark table/>
                    <PingTargets table cells=points/>
                    {tags}
                    {targets}
                </div>
            </section>
            <section class="tray" aria-label="Tray">
                {tray}
            </section>
        </div>
        {move || {
            table
                .drag
                .get()
                .filter(|held| held.moved)
                .map(|held| {
                    let (domino, facing) = table
                        .play
                        .with(|p| {
                            (p.game().dominoes()[held.index], p.game().facing(held.index))
                        });
                    let at = format!(
                        "--cell:{}px;left:{}px;top:{}px",
                        held.cell,
                        held.now.0 + held.hold.0 * held.cell,
                        held.now.1 + held.hold.1 * held.cell,
                    );
                    view! {
                        <div class="ghost" style=at aria-hidden="true">
                            <Bone domino facing=move || facing.unwrap_or(Direction::Right)/>
                        </div>
                    }
                })
        }}
        <p class="help">
            "Drag a domino onto the board. "
            // The stylesheet shows the words that fit the pointer.
            <span class="by-mouse">
                "Click it to turn it clockwise. "
                "Keyboard: Tab to a domino, Enter to turn it, arrow keys to place or move it, "
                "Delete to send it back."
            </span>
            <span class="by-touch">
                "Tap it to turn it clockwise. Drag it off the board to send it back."
            </span>
            {shared.is_none_or(Shared::together).then_some(" Hint explains the next step.")}
            {run
                .is_some()
                .then_some(
                    " A diamond marks a locked domino: lifting, moving, or turning it costs a lift.",
                )}
        </p>
        <p class="said" role="status">{move || table.said.get()}</p>
    }
}

/// A domino's button, on the board or in the tray.
#[component]
fn Piece(table: Table, index: usize) -> impl IntoView {
    // A run's swap power changes what is on a domino.
    let domino = Memo::new(move |_| table.play.with(|p| p.game().dominoes()[index]));
    let locked = move || table.play.with(|p| p.is_locked(index));
    let facing = move || {
        table
            .play
            .with(|p| p.game().facing(index))
            .unwrap_or(Direction::Right)
    };
    // The top left of the two cells, wherever the first half is.
    let corner = move || {
        table.play.with(|p| {
            let [(a, _), (b, _)] = p.game().placement(index)?.halves();
            Some((a, a.min(b)))
        })
    };
    let held = move || {
        table
            .drag
            .get()
            .is_some_and(|held| held.moved && held.index == index)
    };

    view! {
        <button
            type="button"
            class="bone"
            class:upright=move || quarter_turns(facing()) % 2 == 1
            class:held=held
            class:locked=locked
            class:theirs=!table.mine(index)
            aria-disabled=(!table.mine(index)).then_some("true")
            class:wrong=move || table.is_wrong(index)
            data-domino=index
            data-facing=move || facing_name(facing())
            data-row=move || corner().map(|(first, _)| first.row)
            data-col=move || corner().map(|(first, _)| first.col)
            style:--col=move || corner().map(|(_, at)| at.col.to_string())
            style:--row=move || corner().map(|(_, at)| at.row.to_string())
            aria-label=move || {
                let words = table.play.with(|p| label(p, index));
                if table.mine(index) {
                    words
                } else {
                    format!("{words}, {}'s", table.partner())
                }
            }
            on:pointerdown=move |event| table.press(index, event)
            on:pointermove=move |event| table.pointer_move(event)
            on:pointerup=move |event| table.release(event)
            on:pointercancel=move |event| table.cancel(event)
            on:click=move |event| table.click(index, event)
            on:keydown=move |event| table.key(index, event)
        >
            {move || view! { <Bone domino=domino.get() facing/> }}
        </button>
    }
}

/// The pattern that fills a fogged cell. It runs across cells, so that the fog
/// reads as one bank and not as tiles.
#[component]
fn Fogbank() -> impl IntoView {
    view! {
        <defs>
            <pattern id="fog" patternUnits="userSpaceOnUse" width="160" height="120">
                <rect class="haze" width="160" height="120"/>
                <ellipse class="wisp" cx="44" cy="34" rx="44" ry="16"/>
                <ellipse class="wisp" cx="70" cy="44" rx="30" ry="18"/>
                <ellipse class="wisp" cx="116" cy="90" rx="40" ry="15"/>
                <ellipse class="wisp" cx="96" cy="82" rx="22" ry="17"/>
            </pattern>
        </defs>
    }
}

/// The icon on a tag: a tick when its rule holds, a cross when it does not.
#[component]
fn Mark(status: RegionStatus) -> impl IntoView {
    let (name, path) = match status {
        RegionStatus::Open => return None,
        RegionStatus::Met => ("met", "M1.5 5.5 4 8 8.5 2"),
        RegionStatus::Broken => ("broken", "M2 2 8 8M8 2 2 8"),
    };
    Some(view! {
        <svg class=name viewBox="0 0 10 10" aria-hidden="true">
            <path d=path/>
        </svg>
    })
}

/// One domino, drawn with its first half on the left and then turned.
#[component]
fn Bone(domino: Domino, facing: impl Fn() -> Direction + Send + 'static) -> impl IntoView {
    let halves = [(domino.first(), 0), (domino.second(), 100)];
    let pips = halves
        .into_iter()
        .flat_map(|(value, left)| {
            draw::pips(value).iter().map(move |&spot| {
                let x = left + 30 + u32::from(spot % 3) * 20;
                let y = 30 + u32::from(spot / 3) * 20;
                view! { <circle cx=x cy=y r="8"/> }
            })
        })
        .collect_view();

    view! {
        <svg
            class="domino"
            viewBox="0 0 200 100"
            aria-hidden="true"
            style:--turn=move || format!("{}deg", quarter_turns(facing()) * 90)
        >
            <rect x="2" y="2" width="196" height="96" rx="12"/>
            <line x1="100" y1="12" x2="100" y2="88"/>
            // Cracks in the bone set, clear of where pips go.
            <path class="wear" d="M8 22l9-4 4-10M192 72l-8 6-1 14M91 6l5 7-2 7"/>
            {pips}
            // Marks a locked domino, between the halves and clear of the pips.
            <path class="lock" d="M100 32l18 18-18 18-18-18z"/>
        </svg>
    }
}
