//! Two players in one room, each in a frame of their own, against the real room
//! service.
//!
//! Start the service first, from the repository root:
//! `cargo run --example room_server`
//!
//! Needs a WebDriver:
//! `CHROMEDRIVER=... cargo test -p web --target wasm32-unknown-unknown`

#![cfg(target_arch = "wasm32")]

use engine::{
    Cell, Difficulty, Direction, GENERATOR_VERSION, Game, Placement, Puzzle, RegionStatus,
    generate, owner,
};
use leptos::wasm_bindgen::closure::Closure;
use leptos::wasm_bindgen::{JsCast, JsValue};
use leptos::web_sys::Element;
use leptos::web_sys::js_sys::{self, Date};
use wasm_bindgen_test::{wasm_bindgen_test, wasm_bindgen_test_configure};

mod common;
use common::{all, call, get, number, open_ghost, open_room, rect, sleep, storage};

wasm_bindgen_test_configure!(run_in_browser);

/// Waits until the page shows what is asked, and says how long that took.
async fn until(document: &JsValue, what: &str, ready: impl Fn(&JsValue) -> bool) -> f64 {
    let from = Date::now();
    while Date::now() - from < 8_000.0 {
        if ready(document) {
            return Date::now() - from;
        }
        sleep(20).await;
    }
    panic!("never {what}; is `cargo run --example room_server` running?");
}

async fn wait_for(document: &JsValue, selector: &str) -> f64 {
    until(document, selector, |page| !all(page, selector).is_empty()).await
}

fn text(document: &JsValue, selector: &str) -> String {
    all(document, selector)
        .iter()
        .map(|element| get(element, "textContent").as_string().expect("text"))
        .collect::<Vec<_>>()
        .join("|")
}

fn click(document: &JsValue, selector: &str) {
    call(&all(document, selector)[0], "click", &[]);
}

/// Sends an event built by the frame's own constructor.
fn send(document: &JsValue, selector: &str, kind: &str, name: &str, init: &[(&str, &str)]) {
    let window = get(document, "defaultView");
    let constructor: js_sys::Function = get(&window, kind).unchecked_into();
    let options = js_sys::Object::new();
    js_sys::Reflect::set(&options, &"bubbles".into(), &true.into()).expect("settable");
    for (key, value) in init {
        js_sys::Reflect::set(&options, &(*key).into(), &(*value).into()).expect("settable");
    }
    let args = js_sys::Array::of2(&name.into(), &options);
    let event = js_sys::Reflect::construct(&constructor, &args).expect("an event");
    call(&all(document, selector)[0], "dispatchEvent", &[event]);
}

fn fill(document: &JsValue, selector: &str, value: &str) {
    let input = &all(document, selector)[0];
    js_sys::Reflect::set(input, &"value".into(), &value.into()).expect("settable");
    send(document, selector, "Event", "input", &[]);
}

fn choose(document: &JsValue, selector: &str, value: &str) {
    let select = &all(document, selector)[0];
    js_sys::Reflect::set(select, &"value".into(), &value.into()).expect("settable");
    send(document, selector, "Event", "change", &[]);
}

/// Takes a domino from the tray to the board by keyboard.
fn lay(document: &JsValue, domino: usize) {
    let selector = format!(".tray button.bone[data-domino='{domino}']");
    send(
        document,
        &selector,
        "KeyboardEvent",
        "keydown",
        &[("key", "ArrowRight")],
    );
}

fn centre(element: &JsValue) -> (f64, f64) {
    let rect = rect(element);
    (
        number(&rect, "left") + number(&rect, "width") / 2.0,
        number(&rect, "top") + number(&rect, "height") / 2.0,
    )
}

/// Drags a domino so that it covers two cells.
async fn drag(document: &JsValue, domino: usize, cells: [Cell; 2]) {
    let selector = format!("button.bone[data-domino='{domino}']");
    let element = all(document, &selector)[0].clone();
    let [a, b] = cells.map(|at| {
        let selector = format!(".cell[data-row='{}'][data-col='{}']", at.row, at.col);
        centre(&all(document, &selector)[0])
    });
    let from = centre(&element);
    let to = ((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0);
    let window = get(document, "defaultView");
    let constructor: js_sys::Function = get(&window, "PointerEvent").unchecked_into();
    for (name, (x, y)) in [
        ("pointerdown", from),
        ("pointermove", to),
        ("pointerup", to),
    ] {
        let options = js_sys::Object::new();
        for (key, value) in [
            ("bubbles", JsValue::from(true)),
            ("pointerId", 1.into()),
            ("button", 0.into()),
            ("isPrimary", true.into()),
            ("clientX", x.into()),
            ("clientY", y.into()),
        ] {
            js_sys::Reflect::set(&options, &key.into(), &value).expect("settable");
        }
        let args = js_sys::Array::of2(&name.into(), &options);
        let event = js_sys::Reflect::construct(&constructor, &args).expect("an event");
        call(&element, "dispatchEvent", &[event]);
        leptos::task::tick().await;
        leptos::task::tick().await;
    }
}

/// Which domino of the tray a placement of the solution uses, and which of
/// its cells takes the first half.
fn domino_for(puzzle: &Puzzle, placed: &Placement) -> (usize, [Cell; 2]) {
    let [(a, x), (b, y)] = placed.halves();
    let domino = (puzzle.dominoes.iter())
        .position(|d| (d.first(), d.second()) == (x, y) || (d.first(), d.second()) == (y, x))
        .expect("in the tray");
    if puzzle.dominoes[domino].first() == x {
        (domino, [a, b])
    } else {
        (domino, [b, a])
    }
}

/// Lays one domino of the solution, turning it in the tray first.
async fn lay_solution(document: &JsValue, puzzle: &Puzzle, placed: &Placement) {
    let (domino, [first, second]) = domino_for(puzzle, placed);
    let turns = if second.col > first.col {
        0
    } else if second.row > first.row {
        1
    } else if second.col < first.col {
        2
    } else {
        3
    };
    let selector = format!("button.bone[data-domino='{domino}']");
    for _ in 0..turns {
        // A click with no count, as Enter makes.
        click(document, &selector);
        leptos::task::tick().await;
    }
    drag(document, domino, [first, second]).await;
}

/// Lays this player's share of the generator's solution. With no seat, lays
/// all of it, as a racer does.
async fn lay_share(document: &JsValue, puzzle: &Puzzle, seat: Option<usize>) {
    for placed in &puzzle.solution {
        let (domino, _) = domino_for(puzzle, placed);
        if seat.is_none_or(|seat| owner(domino) == seat) {
            lay_solution(document, puzzle, placed).await;
        }
    }
}

fn laid(document: &JsValue) -> usize {
    all(document, ".board .bone").len()
}

fn item(key: &str) -> Option<String> {
    call(&storage(), "getItem", &[key.into()]).as_string()
}

struct Player {
    frame: Element,
    page: JsValue,
    /// Dropping this takes the app down.
    mounted: Box<dyn std::any::Any>,
}

impl Player {
    fn arrive(room: Option<String>) -> Player {
        let (frame, page, mounted) = open_room(room);
        Player {
            frame,
            page,
            mounted: Box::new(mounted),
        }
    }

    fn leave(self) {
        drop(self.mounted);
        self.frame.remove();
    }
}

/// Ann opens a room and Bo follows the link. Both tabs share one storage here,
/// so Ann's seat is taken out of it before Bo arrives, as on another machine.
async fn two_players() -> (Player, Player, String) {
    players(false).await
}

async fn players(race: bool) -> (Player, Player, String) {
    call(&storage(), "clear", &[]);
    let ann = Player::arrive(None);
    click(&ann.page, "button.friend");
    wait_for(&ann.page, "input.nickname").await;
    fill(&ann.page, "input.nickname", "Ann");
    if race {
        choose(&ann.page, "#room-kind", "race");
    }
    click(&ann.page, "button.open-room");
    wait_for(&ann.page, ".invite").await;
    if race {
        assert!(
            all(&ann.page, ".board").is_empty(),
            "no board to study alone"
        );
        assert!(text(&ann.page, ".countdown").contains("when your friend joins"));
    }
    let link = text(&ann.page, ".invite");
    let (_, id) = link.split_once("?room=").expect("a link to the room");
    let id = id.to_string();
    assert_eq!(id.len(), 32, "{link}");

    let seat = format!("boneyard.seat.{id}");
    assert!(item(&seat).is_some(), "Ann's seat is kept");
    call(&storage(), "removeItem", &[seat.as_str().into()]);

    let bo = Player::arrive(Some(id.clone()));
    wait_for(&bo.page, "button.join-room").await;
    assert!(text(&bo.page, ".lobby").contains("Ann"), "who is there");
    // Reading the room again must not replace the box being typed in.
    let typing = all(&bo.page, "input.nickname")[0].clone();
    sleep(1_500).await;
    assert_eq!(all(&bo.page, "input.nickname")[0], typing);
    fill(&bo.page, "input.nickname", "Bo");
    click(&bo.page, "button.join-room");
    wait_for(&bo.page, ".players").await;
    until(&ann.page, "Bo shown to Ann", |page| {
        text(page, ".players li") == "Ann (you)|Bo"
    })
    .await;
    assert_eq!(text(&bo.page, ".players li"), "Ann|Bo (you)");
    (ann, bo, id)
}

#[wasm_bindgen_test]
async fn a_move_shows_on_the_other_screen_within_two_seconds() {
    let (ann, bo, _) = two_players().await;
    assert_eq!((laid(&ann.page), laid(&bo.page)), (0, 0));

    lay(&ann.page, 0);
    let took = until(&bo.page, "Ann's move", |page| laid(page) == 1).await;
    assert!(took <= 2_000.0, "{took} ms");

    // And back again.
    lay(&bo.page, 1);
    until(&ann.page, "Bo's move", |page| laid(page) == 2).await;
    let selector = ".board button.bone[data-domino='1']";
    send(
        &bo.page,
        selector,
        "KeyboardEvent",
        "keydown",
        &[("key", "Delete")],
    );
    // Before any answer can have arrived.
    leptos::task::tick().await;
    leptos::task::tick().await;
    assert_eq!(laid(&bo.page), 1, "a player's own move shows at once");
    let took = until(&ann.page, "Bo's move", |page| laid(page) == 1).await;
    assert!(took <= 2_000.0, "{took} ms");
    assert_eq!(text(&ann.page, "[role=alert]"), "");
    ann.leave();
    bo.leave();
}

#[wasm_bindgen_test]
async fn a_reload_rejoins_the_same_seat() {
    let (ann, bo, id) = two_players().await;
    lay(&bo.page, 1);
    until(&ann.page, "Bo's move", |page| laid(page) == 1).await;
    let dealt = text(&bo.page, ".seed");

    bo.leave();
    // No name is asked for, and no third seat is taken.
    let bo = Player::arrive(Some(id));
    wait_for(&bo.page, ".players").await;
    assert_eq!(text(&bo.page, ".players li"), "Ann|Bo (you)");
    assert_eq!(text(&bo.page, ".seed"), dealt);
    until(&bo.page, "the board as left", |page| laid(page) == 1).await;
    assert!(all(&bo.page, "input.nickname").is_empty());
    ann.leave();
    bo.leave();
}

#[wasm_bindgen_test]
async fn a_dropped_connection_is_picked_up_again() {
    let (ann, bo, _) = two_players().await;
    let window = js_sys::global();
    let real = get(&window, "fetch");
    let broken = Closure::<dyn Fn() -> js_sys::Promise>::new(|| {
        js_sys::Promise::reject(&"no network".into())
    });
    js_sys::Reflect::set(&window, &"fetch".into(), broken.as_ref()).expect("settable");
    until(&bo.page, "a lost connection", |page| {
        text(page, ".link-state").contains("Lost the connection")
    })
    .await;
    // A move that cannot be sent is taken back.
    lay(&bo.page, 1);
    until(&bo.page, "the move taken back", |page| laid(page) == 0).await;

    js_sys::Reflect::set(&window, &"fetch".into(), &real).expect("settable");
    until(&bo.page, "the connection back", |page| {
        text(page, ".link-state").is_empty()
    })
    .await;
    lay(&ann.page, 0);
    until(&bo.page, "Ann's move", |page| laid(page) == 1).await;
    ann.leave();
    bo.leave();
}

#[wasm_bindgen_test]
async fn two_players_solve_a_board_together() {
    let (ann, bo, _) = two_players().await;
    let seed = text(&ann.page, ".lobby .seed");
    let seed = seed
        .strip_prefix("seed ")
        .and_then(|seed| seed.parse().ok());
    let puzzle =
        generate(seed.expect("a seed"), Difficulty::Easy, GENERATOR_VERSION).expect("a board");
    let dominoes = puzzle.dominoes.len();
    let half = dominoes.div_ceil(2);
    assert_eq!(all(&ann.page, ".tray ul.mine button").len(), half);
    assert_eq!(all(&bo.page, ".tray ul.mine button").len(), dominoes - half);

    // Ann cannot move one of Bo's.
    lay(&ann.page, 1);
    sleep(100).await;
    assert_eq!(laid(&ann.page), 0);
    assert!(text(&ann.page, ".said").contains("Bo's"));

    lay_share(&ann.page, &puzzle, Some(0)).await;
    until(&bo.page, "Ann's half", |page| laid(page) == half).await;
    lay_share(&bo.page, &puzzle, Some(1)).await;
    for page in [&ann.page, &bo.page] {
        until(page, "the board solved", |page| {
            text(page, ".message").starts_with("Solved")
        })
        .await;
    }
    assert!(all(&ann.page, ".pings").is_empty(), "the room has ended");
    ann.leave();
    bo.leave();
}

#[wasm_bindgen_test]
async fn a_ping_reaches_the_partner() {
    let (ann, bo, _) = two_players().await;
    click(&ann.page, "button.ping-look");
    wait_for(&ann.page, "button.point").await;
    click(&ann.page, "button.point");
    wait_for(&bo.page, ".ping-mark").await;
    assert!(text(&bo.page, ".ping-heard").starts_with("Ann: “Look here” (row "));
    assert!(all(&ann.page, ".ping-mark").is_empty(), "not to oneself");
    assert!(all(&ann.page, "button.point").is_empty());

    click(&bo.page, "button.ping-nice");
    until(&ann.page, "Bo's ping", |page| {
        text(page, ".ping-heard") == "Bo: “Nice”"
    })
    .await;
    ann.leave();
    bo.leave();
}

#[wasm_bindgen_test]
async fn a_room_on_a_catacombs_board_is_fogged_for_both() {
    call(&storage(), "clear", &[]);
    let ann = Player::arrive(None);
    click(&ann.page, "button.friend");
    wait_for(&ann.page, "input.nickname").await;
    fill(&ann.page, "input.nickname", "Ann");
    choose(&ann.page, "#room-size", "catacombs-1");
    click(&ann.page, "button.open-room");
    wait_for(&ann.page, ".board .cell.fogged").await;
    assert_eq!(text(&ann.page, ".lobby .seed"), "Catacombs: Board 1");
    let link = text(&ann.page, ".invite");
    let (_, id) = link.split_once("?room=").expect("a link");
    call(
        &storage(),
        "removeItem",
        &[format!("boneyard.seat.{id}").into()],
    );

    let bo = Player::arrive(Some(id.to_string()));
    wait_for(&bo.page, "button.join-room").await;
    fill(&bo.page, "input.nickname", "Bo");
    click(&bo.page, "button.join-room");
    wait_for(&bo.page, ".board .cell.fogged").await;
    assert_eq!(
        all(&bo.page, ".cell.fogged").len(),
        all(&ann.page, ".cell.fogged").len()
    );
    ann.leave();
    bo.leave();
}

/// The board a racer's page says it is on.
fn raced_board(page: &JsValue) -> Puzzle {
    let seed = text(page, ".lobby .seed");
    let seed = seed.strip_prefix("seed ").and_then(|s| s.parse().ok());
    generate(seed.expect("a seed"), Difficulty::Easy, GENERATOR_VERSION).expect("a board")
}

#[wasm_bindgen_test]
async fn a_race_counts_down_is_judged_and_is_rematched() {
    let (ann, bo, _) = players(true).await;
    for page in [&ann.page, &bo.page] {
        until(page, "the countdown", |page| {
            text(page, ".countdown").starts_with("Starting in")
        })
        .await;
        assert!(all(page, ".board").is_empty(), "no board before the start");
    }
    wait_for(&ann.page, ".board").await;
    wait_for(&bo.page, ".board").await;
    let puzzle = raced_board(&ann.page);
    assert_eq!(puzzle, raced_board(&bo.page));
    let regions = puzzle.board.regions().len();
    assert_eq!(
        text(&bo.page, ".rival"),
        format!("Ann: 0 of {regions} regions")
    );
    // Every domino is a racer's own, and there is no hint or ping.
    let dominoes = puzzle.dominoes.len();
    assert_eq!(all(&bo.page, ".tray button.bone").len(), dominoes);
    assert!(all(&bo.page, "button.hint").is_empty());
    assert!(all(&bo.page, ".pings").is_empty());
    assert!(all(&bo.page, "button.rematch").is_empty());

    lay_share(&ann.page, &puzzle, None).await;
    until(&ann.page, "Ann's win", |page| {
        text(page, ".result-line").starts_with("You won in ")
    })
    .await;
    until(&bo.page, "Ann's win", |page| {
        text(page, ".result-line").starts_with("Ann won in ")
    })
    .await;
    assert_eq!(
        text(&bo.page, ".rival"),
        format!("Ann: {regions} of {regions} regions")
    );
    assert_eq!(laid(&bo.page), 0, "none of Ann's dominoes");
    // The race is over, so the loser's board stays as it was.
    lay(&bo.page, 0);
    sleep(100).await;
    assert_eq!(laid(&bo.page), 0);
    let wide = number(&get(&bo.page, "documentElement"), "scrollWidth");
    assert!(wide <= 360.0, "{wide} px");

    click(&bo.page, "button.rematch");
    let old = puzzle.seed;
    for page in [&ann.page, &bo.page] {
        until(page, "a new board", |page| {
            !all(page, ".board").is_empty() && text(page, ".lobby .seed") != format!("seed {old}")
        })
        .await;
        assert_eq!(laid(page), 0);
        assert!(all(page, "button.rematch").is_empty());
    }
    assert_eq!(raced_board(&ann.page), raced_board(&bo.page));
    ann.leave();
    bo.leave();
}

/// Notes each new number of regions a ghost is shown to have completed, and
/// when it was first shown, until it has done them all.
async fn watch_ghost(page: &JsValue, from: f64, regions: usize) -> Vec<(usize, f64)> {
    let mut seen = vec![(0, 0.0)];
    while seen.last().map(|&(met, _)| met) != Some(regions) {
        assert!(Date::now() - from < 20_000.0, "the ghost stopped: {seen:?}");
        let line = text(page, ".rival");
        let met = line
            .strip_prefix("Ann's ghost: ")
            .and_then(|rest| rest.split(' ').next()?.parse().ok());
        if let Some(met) = met
            && seen.last().map(|&(last, _)| last) != Some(met)
        {
            seen.push((met, Date::now() - from));
        }
        sleep(20).await;
    }
    seen
}

#[wasm_bindgen_test]
async fn a_ghost_replays_at_its_original_pace() {
    call(&storage(), "clear", &[]);
    let ann = Player::arrive(None);
    click(&ann.page, "button.friend");
    wait_for(&ann.page, "input.nickname").await;
    fill(&ann.page, "input.nickname", "Ann");
    choose(&ann.page, "#room-kind", "solo");
    click(&ann.page, "button.open-room");
    wait_for(&ann.page, ".board").await;
    let from = Date::now();
    assert!(all(&ann.page, ".invite").is_empty(), "nothing to send yet");
    let puzzle = raced_board(&ann.page);
    let regions = puzzle.board.regions().len();

    // Ann takes a while over each domino, and what that completes is noted.
    let mut game = Game::new(puzzle.board.clone(), puzzle.dominoes.clone());
    let mut made = vec![(0, 0.0)];
    for placed in &puzzle.solution {
        sleep(900).await;
        lay_solution(&ann.page, &puzzle, placed).await;
        let (domino, [first, second]) = domino_for(&puzzle, placed);
        while game.facing(domino) != Some(facing(first, second)) {
            game.rotate(domino).expect("in the tray");
        }
        game.place(domino, first).expect("its place");
        let met = (game.statuses().iter())
            .filter(|&&status| status == RegionStatus::Met)
            .count();
        if made.last().map(|&(last, _)| last) != Some(met) {
            made.push((met, Date::now() - from));
        }
    }
    until(&ann.page, "Ann's time", |page| {
        text(page, ".result-line").starts_with("Solved in ")
    })
    .await;
    let link = text(&ann.page, ".invite");
    let (_, id) = link.split_once("?ghost=").expect("a link to the ghost");
    let id = id.to_string();
    ann.leave();
    call(&storage(), "clear", &[]);

    let (frame, page, mounted) = open_ghost(id);
    wait_for(&page, "button.challenge").await;
    assert!(text(&page, ".lobby").contains("Ann solved an Easy board in "));
    assert!(all(&page, ".board").is_empty());
    fill(&page, "input.nickname", "Bo");
    click(&page, "button.challenge");
    wait_for(&page, ".board").await;
    let seen = watch_ghost(&page, Date::now(), regions).await;

    // Each step comes when Ann's did. A page looks at its clock four times a
    // second, and a move takes a moment to reach the server.
    let steps = |list: &[(usize, f64)]| list.iter().map(|&(met, _)| met).collect::<Vec<_>>();
    assert_eq!(steps(&seen), steps(&made));
    for (&(met, then), &(_, now)) in made.iter().zip(&seen) {
        assert!(
            (now - then).abs() < 700.0,
            "{met}: {then} ms, then {now} ms"
        );
    }

    // Bo finishes after the ghost, and gets a link of their own.
    lay_share(&page, &puzzle, None).await;
    until(&page, "the result", |page| {
        text(page, ".result-line").starts_with("Ann's ghost won: ")
    })
    .await;
    assert!(text(&page, ".invite").contains("?ghost="));
    let wide = number(&get(&page, "documentElement"), "scrollWidth");
    assert!(wide <= 360.0, "{wide} px");
    drop(mounted);
    frame.remove();
}

/// Which way a domino faces with its halves on these cells.
fn facing(first: Cell, second: Cell) -> Direction {
    if second.col > first.col {
        Direction::Right
    } else if second.row > first.row {
        Direction::Down
    } else if second.col < first.col {
        Direction::Left
    } else {
        Direction::Up
    }
}
