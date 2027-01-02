//! Playing with a friend: opening a room, joining one by its link, and keeping
//! the two boards in step.

use std::time::Duration;

use engine::{
    Difficulty, GENERATOR_VERSION, Game, Move, NAME_LENGTH, Ping, Pinged, Puzzle, RoomReply,
    RoomView, SEATS, nickname,
};
use leptos::ev::SubmitEvent;
use leptos::prelude::*;
use leptos::web_sys::js_sys::{Date, Reflect};

use crate::app::random_seed;
use crate::deal::{LEVELS, catacombs, name, room_request, room_world_request};
use crate::map;
use crate::net;
use crate::store;
use crate::sync::{Sync, pace};
use crate::table::{Play, PlayTable, Shared};

/// How often, in milliseconds, to look at whether a read is due.
const LOOK: u64 = 250;

const UNREACHED: &str = "Could not reach the server. Try again.";

/// Where the player has got to.
#[derive(Clone, PartialEq)]
enum Stage {
    /// No room yet.
    Opening,
    /// Asking what is at the link.
    Looking,
    /// There is a free seat. The names are who is there.
    Joining(Vec<String>),
    Full,
    Gone,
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

/// The request for the board a room plays on.
fn request_for(view: &RoomView) -> String {
    match &view.world {
        Some(id) => room_world_request(id),
        None => room_request(view.generator_version, view.difficulty, view.seed),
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
        let stage = self.stage.get_untracked();
        let watching = match stage {
            Stage::Looking | Stage::Joining(_) => true,
            // The room ends when its board is solved.
            Stage::Playing => self
                .sync
                .with_value(|sync| sync.as_ref().is_some_and(|s| !s.over() && !s.busy())),
            Stage::Opening | Stage::Full | Stage::Gone | Stage::Dealing => false,
        };
        let due =
            Date::now() - self.read_at.get_value() >= pace(hidden, self.failures.get_untracked());
        if watching && due && !self.reading.get_value() && !self.waiting.get_value() {
            self.read();
        }
    }

    fn read(self) {
        let Some(id) = self.id.get_value() else {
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
            if let Some(view) = reply.room {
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
        self.stage.set(Stage::Dealing);
        if view.generator_version > GENERATOR_VERSION {
            self.notice
                .set("This room needs a newer page. Reload.".to_string());
            return;
        }
        let request = request_for(&view);
        self.world.set_value(view.world.clone());
        self.entered.set_value(Some(view));
        self.deal.run(request);
    }

    /// The board has been built.
    fn dealt(self, request: &str, puzzle: &Puzzle) {
        let wanted = self
            .entered
            .get_value()
            .filter(|view| request_for(view) == request);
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
        let Some((game, names, pings)) = self.sync.with_value(|sync| {
            let sync = sync.as_ref()?;
            Some((sync.shown(), sync.names().to_vec(), sync.pings().to_vec()))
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
        leptos::task::spawn_local(async move {
            let answer = net::ask("POST", &url, Some(&seat.token)).await;
            if self.left() {
                return;
            }
            self.reached(&answer);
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

    /// `board` is a size, for a random board, or a world board's ID.
    fn open(self, nick: &str, board: &str) {
        let action = match LEVELS.into_iter().find(|&level| name(level) == board) {
            Some(level) => format!(
                "action=create&seed={}&difficulty={}&generator_version={GENERATOR_VERSION}",
                random_seed(),
                name(level).to_lowercase()
            ),
            None => format!("action=create&board={board}"),
        };
        self.press(nick, action);
    }

    fn join(self, nick: &str) {
        if let Some(id) = self.id.get_value() {
            self.press(nick, format!("action=join&id={id}"));
        }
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

/// The link to the room, with a button that copies it.
#[component]
fn Invite(link: String) -> impl IntoView {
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
            <span>"Send this link to your friend:"</span>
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
    /// The room to go to, or none to open one.
    id: Option<String>,
    /// Asked to build a room's board.
    deal: Callback<String>,
    /// The last board built, with the request for it.
    dealt: RwSignal<Option<(String, Puzzle)>>,
    /// Leaves this room, to open another.
    on_leave: Callback<()>,
) -> impl IntoView {
    let first = if id.is_some() {
        Stage::Looking
    } else {
        Stage::Opening
    };
    net::show_in_address(id.as_deref());
    let friends = Friends {
        api,
        id: StoredValue::new(id),
        seat: StoredValue::new(None),
        entered: StoredValue::new(None),
        sync: StoredValue::new(None),
        stage: RwSignal::new(first),
        board: RwSignal::new(None),
        game: RwSignal::new(None),
        names: RwSignal::new(Vec::new()),
        pings: RwSignal::new(Vec::new()),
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
    let open = move |event: SubmitEvent| {
        event.prevent_default();
        friends.open(&nick.get_untracked(), &chosen.get_untracked());
    };
    let join = move |event: SubmitEvent| {
        event.prevent_default();
        friends.join(&nick.get_untracked());
    };
    let another = move || {
        view! {
            <button type="button" class="leave" on:click=move |_| on_leave.run(())>
                "Open another room"
            </button>
        }
    };
    let panel = move || match friends.stage.get() {
        Stage::Opening => view! {
            <div class="panel">
                <h2>"With a friend"</h2>
                <p>
                    "Open a room, send the link, and solve one board together. "
                    "You each get half the bones."
                </p>
                <form on:submit=open novalidate>
                    <Nickname text=nick/>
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
                        {world_options(&chosen.get_untracked())}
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
        Stage::Full => view! {
            <div class="panel">
                <p>"Both seats in that room are taken."</p>
                {another()}
            </div>
        }
        .into_any(),
        Stage::Gone => view! {
            <div class="panel">
                <p>"That room has ended, or the link is wrong. Rooms last a day."</p>
                {another()}
            </div>
        }
        .into_any(),
        Stage::Dealing | Stage::Playing => {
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
                        (friends.names.with(Vec::len) < SEATS)
                            .then(|| link.clone().map(|link| view! { <Invite link/> }))
                    }}
                    {another()}
                </div>
            }
            .into_any()
        }
    };
    // Built once: the room's changes reach it through `game`.
    let table = move || {
        let puzzle = friends.board.get()?;
        let game = friends.game.get_untracked()?;
        let board = board_name(friends.world.get_value().as_deref(), puzzle.seed);
        let shared = Shared {
            game: friends.game,
            seat: friends.seat.get_value()?.number,
            names: friends.names,
            pings: friends.pings,
            on_move: Callback::new(move |mv| friends.moved(mv)),
            on_ping: Callback::new(move |ping| friends.ping(ping)),
        };
        let play = Play::Shared(game);
        Some(view! {
            <p class="readout seed">{board}</p>
            <PlayTable puzzle play started=false elapsed_ms=0 shared/>
        })
    };

    view! {
        <section class="lobby" aria-label="With a friend" node_ref=root>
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
            {table}
        </section>
    }
}
