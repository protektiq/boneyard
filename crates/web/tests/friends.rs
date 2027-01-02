//! Two players in one room, each in a frame of their own, against the real room
//! service.
//!
//! Start the service first, from the repository root:
//! `cargo run --example room_server`
//!
//! Needs a WebDriver:
//! `CHROMEDRIVER=... cargo test -p web --target wasm32-unknown-unknown`

#![cfg(target_arch = "wasm32")]

use leptos::wasm_bindgen::closure::Closure;
use leptos::wasm_bindgen::{JsCast, JsValue};
use leptos::web_sys::Element;
use leptos::web_sys::js_sys::{self, Date};
use wasm_bindgen_test::{wasm_bindgen_test, wasm_bindgen_test_configure};

mod common;
use common::{all, call, get, open_room, sleep, storage};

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
    call(&storage(), "clear", &[]);
    let ann = Player::arrive(None);
    click(&ann.page, "button.friend");
    wait_for(&ann.page, "input.nickname").await;
    fill(&ann.page, "input.nickname", "Ann");
    click(&ann.page, "button.open-room");
    wait_for(&ann.page, ".invite").await;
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
    let selector = ".board button.bone[data-domino='0']";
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
    assert_eq!(laid(&bo.page), 0, "a player's own move shows at once");
    let took = until(&ann.page, "Bo's move", |page| laid(page) == 0).await;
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
    lay(&bo.page, 0);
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
