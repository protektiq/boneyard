//! Playing with a friend: opening a room, joining one by its link, and keeping
//! the two boards in step, or racing on two boards that are alike. A friend
//! who is away can be raced as a ghost: the progress of an attempt they made
//! alone, replayed.

use std::time::Duration;

use engine::{
    Difficulty, GENERATOR_VERSION, Game, Ghost, GhostCard, Move, NAME_LENGTH, Ping, Pinged, Puzzle,
    RaceView, RoomReply, RoomView, SEATS, nickname,
};
use leptos::ev::SubmitEvent;
use leptos::prelude::*;
use leptos::web_sys::js_sys::{Date, Reflect};

use crate::app::random_seed;
use crate::clock;
use crate::deal::{LEVELS, catacombs, name, room_request, room_world_request};
use crate::focus;
use crate::map;
use crate::net;
use crate::store;
use crate::sync::{RESULT, Sync, pace, pace_for_start};
use crate::table::{Play, PlayTable, Shared};

/// How often, in milliseconds, to look at whether a read is due.
const LOOK: u64 = 250;

const UNREACHED: &str = "Could not reach the server. Try again.";

/// What a link leads to.
#[derive(Clone)]
pub enum Link {
    Room(String),
    Ghost(String),
}

/// How the players of a new room play, as the form names it.
const COOP: &str = "coop";
const RACE: &str = "race";
const SOLO: &str = "solo";

/// Where the player has got to.
#[derive(Clone, PartialEq)]
enum Stage {
    /// No room yet.
    Opening,
    /// Asking what is at the link.
    Looking,
    /// There is a free seat. The names are who is there.
    Joining(Vec<String>),
    /// A ghost is there to be raced.
    Challenge(GhostCard),
    Full,
    Gone,
    /// Seated in a race that names no board until the other seat is taken.
    Waiting,
    /// Seated, and the board is being built.
    Dealing,
    Playing,
}

#[derive(Clone)]
struct Seat {
    id: String,
    token: String,
    number: usize,
}

/// The request for the board a room plays on, once it names one.
fn request_for(view: &RoomView) -> Option<String> {
    match &view.world {
        Some(id) => Some(room_world_request(id)),
        None => {
            let seed = view.seed?;
            Some(room_request(view.generator_version, view.difficulty, seed))
        }
    }
}

/// Which board this is, in words.
fn board_name(world: Option<&str>, seed: u64) -> String {
    match world {
        Some(id) => {
            let world = catacombs();
            format!("{}: {}", world.name, map::title(&world, id))
        }
        None => format!("seed {seed}"),
    }
}

#[derive(Clone, Copy)]
struct Friends {
    api: &'static str,
    id: StoredValue<Option<String>>,
    /// The ghost a link named.
    ghost: StoredValue<Option<String>>,
    seat: StoredValue<Option<Seat>>,
    /// The room as it was when the seat was taken, until the board is built.
    entered: StoredValue<Option<RoomView>>,
    sync: StoredValue<Option<Sync>>,
    stage: RwSignal<Stage>,
    /// The board, set once.
    board: RwSignal<Option<Puzzle>>,
    /// The shared game as it should show.
    game: RwSignal<Option<Game>>,
    names: RwSignal<Vec<String>>,
    pings: RwSignal<Vec<Pinged>>,
    /// The race, if the room is one. How long is left to the start is not
    /// kept here.
    race: RwSignal<Option<RaceView>>,
    /// When the race starts, by this page's clock.
    starts_at: StoredValue<f64>,
    /// The whole seconds left to the start, while counting down.
    count: RwSignal<Option<u32>>,
    /// How long a race run alone has been under way, until it is solved.
    ran: RwSignal<f64>,
    /// The world board the room plays on, if it is one.
    world: StoredValue<Option<String>>,
    /// Requests that have failed in a row.
    failures: RwSignal<u32>,
    /// Why the last press did not work.
    notice: RwSignal<String>,
    /// Whether a press is waiting for its answer.
    waiting: StoredValue<bool>,
    reading: StoredValue<bool>,
    read_at: StoredValue<f64>,
    deal: Callback<String>,
}

fn hexadecimal(text: &str) -> String {
    text.bytes().map(|byte| format!("{byte:02x}")).collect()
}

impl Friends {
    /// Whether the screen has been left, which makes any answer unwanted.
    fn left(self) -> bool {
        self.stage.try_get_untracked().is_none()
    }

    fn reached(self, answer: &Option<(u16, RoomReply)>) {
        let failed = answer.as_ref().is_none_or(|(status, _)| *status >= 500);
        let failures = self.failures.get_untracked();
        let next = if failed {
            failures.saturating_add(1)
        } else {
            0
        };
        if next != failures {
            self.failures.set(next);
        }
    }

    /// Reads the room if it is time to.
    fn look(self, hidden: bool) {
        self.tick();
        let stage = self.stage.get_untracked();
        // A finished race may yet be rematched, so it is still read, slower.
        let mut finished = false;
        let watching = match stage {
            Stage::Looking | Stage::Joining(_) | Stage::Waiting => true,
            Stage::Challenge(_) => false,
            // A shared room ends when its board is solved.
            Stage::Playing => self.sync.with_value(|sync| {
                sync.as_ref().is_some_and(|sync| {
                    // Only a race against someone can be dealt again.
                    let raced = sync.race().is_some_and(|race| !race.alone);
                    finished = raced && sync.over();
                    !sync.busy() && (raced || !sync.over())
                })
            }),
            Stage::Opening | Stage::Full | Stage::Gone | Stage::Dealing => false,
        };
        let failures = self.failures.get_untracked();
        let wait = if finished {
            pace_for_start(hidden, failures).max(RESULT)
        } else if stage == Stage::Waiting {
            pace_for_start(hidden, failures)
        } else {
            pace(hidden, failures)
        };
        let due = Date::now() - self.read_at.get_value() >= wait;
        if watching && due && !self.reading.get_value() && !self.waiting.get_value() {
            self.read();
        }
    }

    /// Shows how long is left to a race's start, and the board once it is
    /// time. A race run alone then shows how long it has been.
    fn tick(self) {
        let since = Date::now() - self.starts_at.get_value();
        if self.count.get_untracked().is_some() {
            let count = (since < 0.0).then(|| (-since / 1000.0).ceil() as u32);
            if self.count.get_untracked() != count {
                self.count.set(count);
            }
        }
        let running = self.race.with_untracked(|race| {
            race.as_ref()
                .is_some_and(|race| race.alone && race.winner.is_none())
        });
        if running && since >= 0.0 {
            self.ran.set(since);
        }
    }

    /// Takes up what a view says of the start.
    fn time(self, view: &RoomView) {
        let race = view.race.as_ref();
        let left = race.and_then(|race| race.starts_in_ms).unwrap_or(0);
        let ran = race.map_or(0, |race| race.ran_ms);
        self.starts_at
            .set_value(Date::now() + left as f64 - ran as f64);
        self.count
            .set((left > 0).then(|| left.div_ceil(1000) as u32));
        self.ran.set(ran as f64);
    }

    /// Asks what is at a link to a ghost.
    fn look_up(self, ghost: String) {
        let url = format!("{}?ghost={ghost}", self.api);
        self.reading.set_value(true);
        self.read_at.set_value(Date::now());
        leptos::task::spawn_local(async move {
            let answer = net::ask("GET", &url, None).await;
            if self.left() {
                return;
            }
            self.reading.set_value(false);
            self.reached(&answer);
            match answer {
                Some((
                    200,
                    RoomReply {
                        ghost: Some(card), ..
                    },
                )) => {
                    self.stage.set(Stage::Challenge(card));
                }
                Some((400 | 404, _)) => self.stage.set(Stage::Gone),
                _ => {}
            }
        });
    }

    fn read(self) {
        let Some(id) = self.id.get_value() else {
            if let Some(ghost) = self.ghost.get_value() {
                self.look_up(ghost);
            }
            return;
        };
        let version = self
            .sync
            .with_value(|sync| sync.as_ref().map(Sync::version));
        let token = self
            .seat
            .get_value()
            .map(|seat| seat.token)
            .or_else(|| store::seat(&id));
        let mut url = format!("{}?id={id}", self.api);
        if let Some(version) = version {
            url = format!("{url}&version={version}");
        }
        self.reading.set_value(true);
        self.read_at.set_value(Date::now());
        leptos::task::spawn_local(async move {
            let answer = net::ask("GET", &url, token.as_deref()).await;
            if self.left() {
                return;
            }
            self.reading.set_value(false);
            self.reached(&answer);
            let Some((status, reply)) = answer else {
                return;
            };
            match status {
                200 => self.found(id, token, reply),
                // No such room, or a link that was never one.
                400 | 404 => self.stage.set(Stage::Gone),
                _ => {}
            }
        });
    }

    /// What a read of a room that is there leads to.
    fn found(self, id: String, token: Option<String>, reply: RoomReply) {
        let stage = self.stage.get_untracked();
        if stage == Stage::Playing {
            if let Some(view) = reply.room
                && !self.dealt_again(&view)
            {
                self.sync.update_value(|sync| {
                    if let Some(sync) = sync {
                        sync.heard(&view);
                    }
                });
                self.publish();
            }
            return;
        }
        let (Some(view), false) = (reply.room, self.waiting.get_value()) else {
            return;
        };
        // Still alone in a race.
        if stage == Stage::Waiting && view.seed.is_none() {
            return;
        }
        match (reply.seat, token) {
            (Some(number), Some(token)) => self.enter(Seat { id, token, number }, view),
            _ if view.names.len() < SEATS => self.stage.set(Stage::Joining(view.names)),
            _ => self.stage.set(Stage::Full),
        }
    }

    /// Takes a seat, and asks for the room's board.
    fn enter(self, seat: Seat, view: RoomView) {
        store::save_seat(&seat.id, &seat.token);
        store::save_room(&seat.id);
        net::show_in_address(Some(&seat.id));
        self.id.set_value(Some(seat.id.clone()));
        self.seat.set_value(Some(seat));
        self.names.set(view.names.clone());
        self.begin(view);
    }

    /// Asks for the board a view names, or waits for it to name one.
    fn begin(self, view: RoomView) {
        self.race.set(untimed(view.race.as_ref()));
        if view.generator_version > GENERATOR_VERSION {
            self.stage.set(Stage::Dealing);
            self.notice
                .set("This room needs a newer page. Reload.".to_string());
            return;
        }
        let Some(request) = request_for(&view) else {
            self.stage.set(Stage::Waiting);
            return;
        };
        self.stage.set(Stage::Dealing);
        self.time(&view);
        self.world.set_value(view.world.clone());
        self.entered.set_value(Some(view));
        self.deal.run(request);
    }

    /// Whether a view is of a rematch's board, which is then dealt in place of
    /// the one on the table.
    fn dealt_again(self, view: &RoomView) -> bool {
        let now = self
            .race
            .with_untracked(|race| race.as_ref().map(|race| race.round));
        let next = view.race.as_ref().map(|race| race.round);
        if next <= now {
            return false;
        }
        self.sync.set_value(None);
        self.board.set(None);
        self.game.set(None);
        self.names.set(view.names.clone());
        self.notice.set(String::new());
        self.begin(view.clone());
        true
    }

    /// The board has been built.
    fn dealt(self, request: &str, puzzle: &Puzzle) {
        let wanted = self
            .entered
            .get_value()
            .filter(|view| request_for(view).as_deref() == Some(request));
        let Some(view) = wanted else {
            return;
        };
        self.entered.set_value(None);
        match Sync::new(puzzle.clone(), &view) {
            Ok(sync) => {
                self.game.set(Some(sync.shown()));
                self.pings.set(sync.pings().to_vec());
                self.sync.set_value(Some(sync));
                self.board.set(Some(puzzle.clone()));
                // Whatever happened while it was being built is read next.
                self.read_at.set_value(0.0);
                self.stage.set(Stage::Playing);
            }
            Err(_) => self.notice.set("This room cannot be shown.".to_string()),
        }
    }

    /// Brings the page up to date with what is known of the room.
    fn publish(self) {
        let Some((game, names, pings, race)) = self.sync.with_value(|sync| {
            let sync = sync.as_ref()?;
            let (names, pings) = (sync.names().to_vec(), sync.pings().to_vec());
            Some((sync.shown(), names, pings, untimed(sync.race())))
        }) else {
            return;
        };
        if self.game.with_untracked(|now| now.as_ref() != Some(&game)) {
            self.game.set(Some(game));
        }
        if self.names.with_untracked(|now| *now != names) {
            self.names.set(names);
        }
        if self.pings.with_untracked(|now| *now != pings) {
            self.pings.set(pings);
        }
        if self.race.with_untracked(|now| *now != race) {
            self.race.set(race);
        }
    }

    /// Sends the next of the player's moves, if none is on its way.
    fn send(self) {
        let mut next = None;
        self.sync.update_value(|sync| {
            next = sync.as_mut().and_then(Sync::send);
        });
        let (Some((version, mv)), Some(seat)) = (next, self.seat.get_value()) else {
            return;
        };
        let (kind, domino, at) = match mv {
            Move::Place { domino, at } => {
                ("place", domino, format!("&row={}&col={}", at.row, at.col))
            }
            Move::Remove { domino } => ("remove", domino, String::new()),
            Move::Rotate { domino } => ("rotate", domino, String::new()),
        };
        let url = format!(
            "{}?action=update&id={}&version={version}&move={kind}&domino={domino}{at}",
            self.api, seat.id
        );
        let round = self.round();
        leptos::task::spawn_local(async move {
            let answer = net::ask("POST", &url, Some(&seat.token)).await;
            if self.left() {
                return;
            }
            self.reached(&answer);
            // A rematch has replaced the board this move was made on.
            if self.round() != round {
                return;
            }
            let gone = matches!(answer, Some((404, _)));
            self.sync.update_value(|sync| {
                let Some(sync) = sync else {
                    return;
                };
                match answer {
                    Some((
                        200,
                        RoomReply {
                            room: Some(view), ..
                        },
                    )) => sync.accepted(&view),
                    Some((
                        409,
                        RoomReply {
                            room: Some(view), ..
                        },
                    )) => sync.outdated(&view),
                    _ => sync.give_up(),
                }
            });
            self.publish();
            if gone {
                self.stage.set(Stage::Gone);
            } else {
                self.send();
            }
        });
    }

    /// Which of a race's boards is on the table.
    fn round(self) -> Option<u32> {
        self.race
            .with_untracked(|race| race.as_ref().map(|race| race.round))
    }

    /// Asks for another board, now that this race is won.
    fn rematch(self) {
        let (Some(seat), Some(round)) = (self.seat.get_value(), self.round()) else {
            return;
        };
        if self.waiting.get_value() {
            return;
        }
        self.waiting.set_value(true);
        self.notice.set(String::new());
        let url = format!("{}?action=rematch&id={}&round={round}", self.api, seat.id);
        leptos::task::spawn_local(async move {
            let answer = net::ask("POST", &url, Some(&seat.token)).await;
            if self.left() {
                return;
            }
            self.waiting.set_value(false);
            self.reached(&answer);
            match answer {
                // A 409 means the other player pressed first, and carries the
                // new board just the same.
                Some((
                    200 | 409,
                    RoomReply {
                        room: Some(view), ..
                    },
                )) => {
                    // A read may have brought it already.
                    self.dealt_again(&view);
                }
                Some((404, _)) => self.stage.set(Stage::Gone),
                _ => self
                    .notice
                    .set("The rematch did not start. Try again.".to_string()),
            }
        });
    }

    fn moved(self, mv: Move) {
        self.sync.update_value(|sync| {
            if let Some(sync) = sync {
                sync.push(mv);
            }
        });
        self.send();
    }

    fn ping(self, ping: Ping) {
        let Some(seat) = self.seat.get_value() else {
            return;
        };
        let kind = match ping {
            Ping::Look(_) => "look",
            Ping::Need(_) => "cell",
            Ping::YourTurn => "turn",
            Ping::Nice => "nice",
        };
        let at = ping
            .cell()
            .map(|at| format!("&row={}&col={}", at.row, at.col));
        let url = format!(
            "{}?action=ping&id={}&ping={kind}{}",
            self.api,
            seat.id,
            at.unwrap_or_default()
        );
        self.notice.set(String::new());
        leptos::task::spawn_local(async move {
            let answer = net::ask("POST", &url, Some(&seat.token)).await;
            if self.left() {
                return;
            }
            self.reached(&answer);
            match answer {
                Some((
                    200,
                    RoomReply {
                        room: Some(view), ..
                    },
                )) => {
                    self.sync.update_value(|sync| {
                        if let Some(sync) = sync {
                            sync.heard(&view);
                        }
                    });
                    self.publish();
                }
                // Not sent again: a late ping would only confuse.
                _ => self
                    .notice
                    .set("That ping did not get through.".to_string()),
            }
        });
    }

    /// Asks to open a room, or to take the free seat in one.
    fn press(self, nick: &str, action: String) {
        if self.waiting.get_value() {
            return;
        }
        let nick = match nickname(nick) {
            Ok(nick) => nick,
            Err(error) => {
                self.notice.set(format!("Choose a name: {error}."));
                return;
            }
        };
        store::save_name(&nick);
        self.notice.set(String::new());
        self.waiting.set_value(true);
        let url = format!("{}?{action}&name={}", self.api, hexadecimal(&nick));
        leptos::task::spawn_local(async move {
            let answer = net::ask("POST", &url, None).await;
            if self.left() {
                return;
            }
            self.waiting.set_value(false);
            self.reached(&answer);
            let Some((status, reply)) = answer else {
                self.notice.set(UNREACHED.to_string());
                return;
            };
            let id = reply.id.or_else(|| self.id.get_value());
            match (status, id, reply.token, reply.seat, reply.room) {
                (200 | 201, Some(id), Some(token), Some(number), Some(view)) => {
                    self.enter(Seat { id, token, number }, view);
                }
                (404, ..) => self.stage.set(Stage::Gone),
                _ => {
                    let why = reply.error.unwrap_or_else(|| UNREACHED.to_string());
                    self.notice.set(format!("That did not work: {why}."));
                    // Perhaps someone else got the seat.
                    self.read_at.set_value(0.0);
                }
            }
        });
    }

    /// `board` is a size, for a random board, or a world board's ID. A race,
    /// with a friend or alone, is on a random board.
    fn open(self, nick: &str, board: &str, mode: &str) {
        let mut action = match LEVELS.into_iter().find(|&level| name(level) == board) {
            Some(level) => format!(
                "action=create&seed={}&difficulty={}&generator_version={GENERATOR_VERSION}",
                random_seed(),
                name(level).to_lowercase()
            ),
            None => format!("action=create&board={board}"),
        };
        if mode != COOP {
            action = format!("{action}&mode={mode}");
        }
        self.press(nick, action);
    }

    /// Asks for a room to race the ghost of the link in.
    fn challenge(self, nick: &str) {
        if let Some(ghost) = self.ghost.get_value() {
            self.press(nick, format!("action=challenge&ghost={ghost}"));
        }
    }

    fn join(self, nick: &str) {
        if let Some(id) = self.id.get_value() {
            self.press(nick, format!("action=join&id={id}"));
        }
    }
}

/// A race as it is kept: without the times to and from its start, which differ
/// with every read.
fn untimed(race: Option<&RaceView>) -> Option<RaceView> {
    race.map(|race| RaceView {
        starts_in_ms: None,
        ran_ms: 0,
        ..race.clone()
    })
}

/// How far the other racer has got, who won, and the tap for another go.
#[component]
fn Scoreboard(friends: Friends) -> impl IntoView {
    let mine = move || friends.seat.get_value().map(|seat| seat.number);
    let other = move || {
        let seat = mine().map_or(1, |seat| (seat + 1) % SEATS);
        let name = friends.names.with(|names| names.get(seat).cloned());
        name.unwrap_or_else(|| "Your friend".to_string())
    };
    let regions = move || {
        friends.board.with(|board| {
            board
                .as_ref()
                .map_or(0, |board| board.board.regions().len())
        })
    };
    let progress = move || {
        let race = friends.race.get()?;
        let of = regions();
        (of > 0).then(|| format!("{}: {} of {of} regions", other(), race.their_met))
    };
    let winner = Memo::new(move |_| friends.race.with(|race| race.as_ref()?.winner));
    let result = move || {
        let won = winner.get()?;
        let who = if Some(won.seat) == mine() {
            "You".to_string()
        } else {
            other()
        };
        Some(format!("{who} won in {}.", clock::text(won.ms as f64)))
    };
    view! {
        <p class="readout rival">{progress}</p>
        <p class="message result-line" class:solved=move || winner.get().is_some() role="status">
            {result}
        </p>
        {move || {
            winner
                .get()
                .is_some()
                .then(|| {
                    view! {
                        <div class="again">
                            <button type="button" class="rematch" on:click=move |_| friends.rematch()>
                                "Rematch"
                            </button>
                        </div>
                    }
                })
        }}
    }
}

/// "an" before Easy, and "a" before the rest.
fn sized(level: Difficulty) -> String {
    let article = if level == Difficulty::Easy { "an" } else { "a" };
    format!("{article} {}", name(level))
}

/// A race run alone: the clock, the ghost being raced, and once it is solved
/// the link that lets a friend race this attempt.
#[component]
fn Attempt(friends: Friends) -> impl IntoView {
    let regions = move || {
        friends.board.with(|board| {
            board
                .as_ref()
                .map_or(0, |board| board.board.regions().len())
        })
    };
    let ghost: Memo<Option<Ghost>> =
        Memo::new(move |_| friends.race.with(|race| race.as_ref()?.ghost.clone()));
    let winner = Memo::new(move |_| friends.race.with(|race| race.as_ref()?.winner));
    // The clock stops at the player's own finish.
    let ran = move || {
        winner
            .get()
            .map_or_else(|| friends.ran.get(), |won| won.ms as f64)
    };
    let progress = move || {
        let of = regions();
        let ghost = ghost.get().filter(|_| of > 0)?;
        let now = ran() as u64;
        let mut line = format!(
            "{}'s ghost: {} of {of} regions",
            ghost.name,
            ghost.met_at(now)
        );
        if now >= ghost.ms() {
            line = format!("{line}, done in {}", clock::text(ghost.ms() as f64));
        }
        Some(line)
    };
    let result = move || {
        let ms = winner.get()?.ms;
        let mine = clock::text(ms as f64);
        Some(match ghost.get() {
            None => format!("Solved in {mine}."),
            // A tie goes to the one who was there first.
            Some(ghost) if ms < ghost.ms() => {
                let theirs = clock::text(ghost.ms() as f64);
                format!("You beat {}'s ghost: {mine} to {theirs}.", ghost.name)
            }
            Some(ghost) => {
                let theirs = clock::text(ghost.ms() as f64);
                format!("{}'s ghost won: {theirs} to your {mine}.", ghost.name)
            }
        })
    };
    let solved = Memo::new(move |_| winner.get().is_some());
    view! {
        <p class="readout ran" role="timer" aria-label="Elapsed time">{move || clock::text(ran())}</p>
        <p class="readout rival">{progress}</p>
        <p class="message result-line" class:solved=move || solved.get() role="status">
            {result}
        </p>
        {move || {
            let seat = friends.seat.get_value().filter(|_| solved.get())?;
            let words = "Send this link so a friend can race your time. It lasts 30 days:";
            Some(view! { <Invite words link=net::ghost_link(&seat.id)/> })
        }}
    }
}

/// The world's boards, to choose among. A friend may play any of them.
fn world_options(chosen: &str) -> impl IntoView + use<> {
    let world = catacombs();
    let options = world
        .all()
        .map(|board| {
            let id = board.id.clone();
            let title = map::title(&world, &id);
            let selected = id == chosen;
            view! { <option value=id selected=selected>{title}</option> }
        })
        .collect_view();
    view! { <optgroup label=world.name.clone()>{options}</optgroup> }
}

/// The nickname box that both forms hold.
#[component]
fn Nickname(text: RwSignal<String>) -> impl IntoView {
    view! {
        <label for="nickname">"Your name"</label>
        <input
            id="nickname"
            class="nickname"
            type="text"
            autocomplete="nickname"
            maxlength=NAME_LENGTH.to_string()
            prop:value=move || text.get()
            on:input=move |event| text.set(event_target_value(&event))
        />
    }
}

/// A link to send, with a button that copies it.
#[component]
fn Invite(words: &'static str, link: String) -> impl IntoView {
    let said = RwSignal::new("");
    let shown = link.clone();
    let copy = move |_| {
        let link = link.clone();
        leptos::task::spawn_local(async move {
            let done = net::copy(&link).await;
            said.try_set(if done {
                "Copied"
            } else {
                "Not copied. Select the link instead."
            });
        });
    };
    view! {
        <p class="share">
            <span>{words}</span>
            <code class="invite">{shown}</code>
            <button type="button" class="copy" on:click=copy>
                "Copy link"
            </button>
            <span class="copied" role="status">{move || said.get()}</span>
        </p>
    }
}

#[component]
pub fn Lobby(
    /// Where the room service answers.
    api: &'static str,
    /// The room or ghost to go to, or none to open a room.
    link: Option<Link>,
    /// Asked to build a room's board.
    deal: Callback<String>,
    /// The last board built, with the request for it.
    dealt: RwSignal<Option<(String, Puzzle)>>,
    /// Leaves this room, to open another.
    on_leave: Callback<()>,
) -> impl IntoView {
    let first = if link.is_some() {
        Stage::Looking
    } else {
        Stage::Opening
    };
    // A link to a ghost stays in the address until its room takes its place.
    let (id, ghost) = match link {
        Some(Link::Room(id)) => (Some(id), None),
        Some(Link::Ghost(ghost)) => (None, Some(ghost)),
        None => (None, None),
    };
    if ghost.is_none() {
        net::show_in_address(id.as_deref());
    }
    let friends = Friends {
        api,
        id: StoredValue::new(id),
        ghost: StoredValue::new(ghost),
        seat: StoredValue::new(None),
        entered: StoredValue::new(None),
        sync: StoredValue::new(None),
        stage: RwSignal::new(first),
        board: RwSignal::new(None),
        game: RwSignal::new(None),
        names: RwSignal::new(Vec::new()),
        pings: RwSignal::new(Vec::new()),
        race: RwSignal::new(None),
        starts_at: StoredValue::new(0.0),
        count: RwSignal::new(None),
        ran: RwSignal::new(0.0),
        world: StoredValue::new(None),
        failures: RwSignal::new(0),
        notice: RwSignal::new(String::new()),
        waiting: StoredValue::new(false),
        reading: StoredValue::new(false),
        read_at: StoredValue::new(0.0),
        deal,
    };
    Effect::new(move || {
        dealt.with(|dealt| {
            if let Some((request, puzzle)) = dealt {
                friends.dealt(request, puzzle);
            }
        });
    });
    let root = NodeRef::<leptos::html::Section>::new();
    // A tab that cannot be seen is read less often, and catches up as soon as
    // it is seen again.
    let hidden = move || {
        root.get_untracked()
            .and_then(|root| root.owner_document())
            .and_then(|document| Reflect::get(&document, &"hidden".into()).ok())
            .and_then(|hidden| hidden.as_bool())
            .unwrap_or(false)
    };
    let every = Duration::from_millis(LOOK);
    if let Ok(interval) = set_interval_with_handle(move || friends.look(hidden()), every) {
        on_cleanup(move || interval.clear());
    }

    let nick = RwSignal::new(store::name());
    let chosen = RwSignal::new(name(Difficulty::Easy).to_string());
    let how = RwSignal::new(COOP);
    let open = move |event: SubmitEvent| {
        event.prevent_default();
        friends.open(
            &nick.get_untracked(),
            &chosen.get_untracked(),
            how.get_untracked(),
        );
    };
    let kind = move |value: String| {
        let picked = [RACE, SOLO].into_iter().find(|&known| known == value);
        how.set(picked.unwrap_or(COOP));
        // A race is on a random board, so a world board cannot stay chosen.
        let random = LEVELS.map(name);
        if how.get_untracked() != COOP && !random.contains(&chosen.get_untracked().as_str()) {
            chosen.set(name(Difficulty::Easy).to_string());
        }
    };
    let join = move |event: SubmitEvent| {
        event.prevent_default();
        friends.join(&nick.get_untracked());
    };
    let challenge = move |event: SubmitEvent| {
        event.prevent_default();
        friends.challenge(&nick.get_untracked());
    };
    let another = move || {
        view! {
            <button type="button" class="leave" on:click=move |_| on_leave.run(())>
                "Open another room"
            </button>
        }
    };
    let alone = Memo::new(move |_| {
        friends
            .race
            .with(|race| race.as_ref().is_some_and(|race| race.alone))
    });
    let panel = move || match friends.stage.get() {
        Stage::Opening => view! {
            <div class="panel">
                <h2>"With a friend"</h2>
                <p>
                    "Open a room and send the link. Solve one board together, with half "
                    "the bones each, or race to solve the same board. If your friend is "
                    "away, set a time for them to race later."
                </p>
                <form on:submit=open novalidate>
                    <Nickname text=nick/>
                    <label for="room-kind">"How"</label>
                    <select
                        id="room-kind"
                        on:change=move |event| kind(event_target_value(&event))
                    >
                        <option value=COOP selected=how.get_untracked() == COOP>
                            "Solve together"
                        </option>
                        <option value=RACE selected=how.get_untracked() == RACE>
                            "Race"
                        </option>
                        <option value=SOLO selected=how.get_untracked() == SOLO>
                            "Set a time to race later"
                        </option>
                    </select>
                    <label for="room-size">"Board"</label>
                    <select
                        id="room-size"
                        on:change=move |event| chosen.set(event_target_value(&event))
                    >
                        <optgroup label="Random">
                            {LEVELS
                                .map(|level| {
                                    let value = name(level);
                                    view! {
                                        <option
                                            value=value
                                            selected=chosen.get_untracked() == value
                                        >
                                            {value}
                                        </option>
                                    }
                                })}
                        </optgroup>
                        {move || {
                            (how.get() == COOP).then(|| world_options(&chosen.get_untracked()))
                        }}
                    </select>
                    <button type="submit" class="open-room">"Open a room"</button>
                </form>
            </div>
        }
        .into_any(),
        Stage::Looking => view! { <p class="readout">"Finding the room…"</p> }.into_any(),
        Stage::Joining(there) => view! {
            <div class="panel">
                <h2>"You are invited"</h2>
                <p class="who">{format!("{} is waiting.", there.join(" and "))}</p>
                <form on:submit=join novalidate>
                    <Nickname text=nick/>
                    <button type="submit" class="join-room">"Join"</button>
                </form>
            </div>
        }
        .into_any(),
        Stage::Challenge(card) => view! {
            <div class="panel">
                <h2>"A ghost to race"</h2>
                <p class="who">
                    {format!(
                        "{} solved {} board in {}. Race them on it, and see their progress \
                         as they made it.",
                        card.name,
                        sized(card.difficulty),
                        clock::text(card.ms as f64),
                    )}
                </p>
                <form on:submit=challenge novalidate>
                    <Nickname text=nick/>
                    <button type="submit" class="challenge">"Race the ghost"</button>
                </form>
            </div>
        }
        .into_any(),
        Stage::Full => view! {
            <div class="panel">
                <p>"Both seats in that room are taken."</p>
                {another()}
            </div>
        }
        .into_any(),
        Stage::Gone => view! {
            <div class="panel">
                <p>
                    {if friends.ghost.get_value().is_some() && friends.id.get_value().is_none() {
                        "That ghost has faded, or the link is wrong. A ghost lasts 30 days."
                    } else {
                        "That room has ended, or the link is wrong. Rooms last a day."
                    }}
                </p>
                {another()}
            </div>
        }
        .into_any(),
        Stage::Waiting | Stage::Dealing | Stage::Playing => {
            let seat = friends.seat.get_value();
            let link = seat.as_ref().map(|seat| net::link_to(&seat.id));
            let mine = seat.map(|seat| seat.number);
            view! {
                <div class="panel">
                    <h2>"In the room"</h2>
                    <ul class="players" aria-live="polite">
                        {move || {
                            friends
                                .names
                                .get()
                                .into_iter()
                                .enumerate()
                                .map(|(number, player)| {
                                    let you = if Some(number) == mine { " (you)" } else { "" };
                                    view! { <li>{format!("{player}{you}")}</li> }
                                })
                                .collect_view()
                        }}
                    </ul>
                    {move || {
                        let words = "Send this link to your friend:";
                        (friends.names.with(Vec::len) < SEATS && !alone.get())
                            .then(|| link.clone().map(|link| view! { <Invite words link/> }))
                    }}
                    {another()}
                </div>
            }
            .into_any()
        }
    };
    let counting = Memo::new(move |_| friends.count.get().is_some());
    let waiting = move || {
        if friends.stage.get() == Stage::Waiting {
            return Some("The race starts when your friend joins.".to_string());
        }
        let count = friends.count.get()?;
        Some(format!("Starting in {count}"))
    };
    // A form goes only once the server has answered, after the press.
    Effect::new(move |before: Option<()>| {
        friends.stage.track();
        if before.is_some() {
            focus::keep(move || root.try_get_untracked().flatten().map(Into::into));
        }
    });
    let raced = Memo::new(move |_| friends.race.with(Option::is_some));
    let won = Signal::derive(move || {
        friends
            .race
            .with(|race| race.as_ref().is_some_and(|race| race.winner.is_some()))
    });
    // Built once for each board: the room's changes reach it through `game`.
    let table = move || {
        // A race's board is not shown before the start.
        if counting.get() {
            return None;
        }
        let puzzle = friends.board.get()?;
        let game = friends.game.get_untracked()?;
        let board = board_name(friends.world.get_value().as_deref(), puzzle.seed);
        let race = raced.get_untracked().then_some(won);
        let shared = Shared {
            game: friends.game,
            seat: friends.seat.get_value()?.number,
            names: friends.names,
            pings: friends.pings,
            on_move: Callback::new(move |mv| friends.moved(mv)),
            on_ping: Callback::new(move |ping| friends.ping(ping)),
            race,
        };
        let play = Play::Shared(game);
        Some(view! {
            <p class="readout seed">{board}</p>
            {race
                .map(|_| {
                    if alone.get_untracked() {
                        view! { <Attempt friends/> }.into_any()
                    } else {
                        view! { <Scoreboard friends/> }.into_any()
                    }
                })}
            <PlayTable puzzle play started=false elapsed_ms=0 shared/>
        })
    };

    view! {
        <section class="lobby" aria-label="With a friend" tabindex="-1" node_ref=root>
            {panel}
            <p class="readout link-state" role="status">
                {move || {
                    // Nothing is tried again from the form that opens a room.
                    let trying = friends.failures.get() > 0
                        && friends.stage.with(|stage| *stage != Stage::Opening);
                    trying.then_some("Lost the connection. Trying again…")
                }}
            </p>
            <p class="notice" role="alert">{move || friends.notice.get()}</p>
            <p class="countdown" role="status">{waiting}</p>
            {table}
        </section>
    }
}
