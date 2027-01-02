//! Loads the built site in a frame: the real page, its worker, and its
//! storage, across reloads.
//!
//! The test runner serves files from `crates/web`, so build the site there
//! first, from the repository root:
//! `trunk build --release --offline=true --dist crates/web/site --public-url /site/ crates/web/index.html`

#![cfg(target_arch = "wasm32")]

use leptos::wasm_bindgen::{JsCast, JsValue};
use leptos::web_sys::Element;
use leptos::web_sys::js_sys;
use wasm_bindgen_test::{wasm_bindgen_test, wasm_bindgen_test_configure};

mod common;
use common::{all, call, get, sleep, storage};

wasm_bindgen_test_configure!(run_in_browser);

const KEY: &str = "boneyard.game";

/// The page's document, once it has been loaded or loaded again.
async fn document_where(frame: &Element, ready: impl Fn(&JsValue) -> bool) -> JsValue {
    for _ in 0..2_000 {
        let document = get(frame, "contentDocument");
        if !document.is_null() && ready(&document) {
            return document;
        }
        sleep(10).await;
    }
    panic!("the site did not get ready; is it built into crates/web/site?");
}

fn dealt(document: &JsValue) -> bool {
    !all(document, ".board .cell").is_empty()
}

fn visit() -> Element {
    let page = leptos::prelude::document();
    let frame = page.create_element("iframe").expect("iframe");
    frame
        .set_attribute("style", "width:360px;height:2000px;border:0")
        .expect("style");
    frame.set_attribute("src", "/site/index.html").expect("src");
    page.body()
        .expect("body")
        .append_child(&frame)
        .expect("append");
    frame
}

fn click(document: &JsValue, selector: &str) {
    call(&all(document, selector)[0], "click", &[]);
}

fn key(document: &JsValue, selector: &str, key: &str) {
    let window = get(document, "defaultView");
    let constructor: js_sys::Function = get(&window, "KeyboardEvent").unchecked_into();
    let options = js_sys::Object::new();
    for (name, value) in [("key", JsValue::from(key)), ("bubbles", true.into())] {
        js_sys::Reflect::set(&options, &name.into(), &value).expect("settable");
    }
    let args = js_sys::Array::of2(&"keydown".into(), &options);
    let event = js_sys::Reflect::construct(&constructor, &args).expect("an event");
    call(&all(document, selector)[0], "dispatchEvent", &[event]);
}

fn text(document: &JsValue, selector: &str) -> String {
    let found = all(document, selector);
    let Some(element) = found.first() else {
        return String::new();
    };
    get(element, "textContent").as_string().expect("text")
}

/// Everything the page shows about the game, apart from the timer.
fn snapshot(document: &JsValue) -> Vec<String> {
    let mut shown = vec![text(document, ".seed")];
    shown.extend(
        all(
            document,
            ".bone, .tag, .cell, button[aria-pressed], .undo, .reset",
        )
        .iter()
        .map(|element| {
            let html = get(element, "outerHTML").as_string().expect("text");
            // Whether focus is on it says nothing about the game.
            html.replace(" tabindex=\"0\"", "")
        }),
    );
    shown.sort();
    shown
}

fn saved() -> Option<String> {
    call(&storage(), "getItem", &[KEY.into()]).as_string()
}

#[wasm_bindgen_test]
async fn a_reload_restores_the_game() {
    call(&storage(), "clear", &[]);
    let frame = visit();
    let document = document_where(&frame, dealt).await;
    let fresh = snapshot(&document);

    click(&document, "button.bone[data-domino='1']");
    sleep(50).await;
    key(&document, "button.bone[data-domino='0']", "ArrowRight");
    // Long enough for the clock to move on.
    sleep(1_300).await;
    let before = snapshot(&document);
    assert_ne!(before, fresh);
    assert_eq!(all(&document, ".board .bone").len(), 1);
    let time = text(&document, ".timer");
    assert_ne!(time, "0:00");

    call(
        &get(&get(&document, "defaultView"), "location"),
        "reload",
        &[],
    );
    let old = document;
    let document = document_where(&frame, |found| *found != old && dealt(found)).await;
    assert_eq!(snapshot(&document), before);
    assert!(text(&document, ".timer") >= time);

    // The moves came back too.
    click(&document, "button.undo");
    sleep(50).await;
    click(&document, "button.undo");
    sleep(50).await;
    assert!(all(&document, ".board .bone").is_empty());
    assert_eq!(
        all(&document, ".bone[data-facing='right']").len(),
        all(&document, ".bone").len()
    );
    frame.remove();
}

#[wasm_bindgen_test]
async fn a_damaged_save_starts_a_new_game() {
    for damaged in ["{\"version\":1,\"puz", "[]", "{\"version\":99}", "\u{0}"] {
        call(&storage(), "setItem", &[KEY.into(), damaged.into()]);
        let frame = visit();
        let document = document_where(&frame, dealt).await;
        assert_eq!(all(&document, ".tray .bone").len(), 5, "{damaged}");
        let now = saved().expect("a save");
        assert!(now.starts_with("{\"version\":2,"), "{damaged}: {now}");
        frame.remove();
    }
}

#[wasm_bindgen_test]
async fn boards_are_dealt_without_stopping_the_page() {
    call(&storage(), "clear", &[]);
    let frame = visit();
    let document = document_where(&frame, dealt).await;

    // The second press finds no board ready. The page answers at once, keeps
    // the board it has, and swaps it when the worker sends another.
    click(&document, ".levels button:nth-child(3)");
    click(&document, ".levels button:nth-child(3)");
    sleep(0).await;
    assert_eq!(text(&document, ".dealing"), "Dealing a Hard board…");
    assert!(dealt(&document));
    let document = document_where(&frame, |found| text(found, ".dealing").is_empty()).await;
    assert_eq!(all(&document, ".bone").len(), 14);

    // With a board ready for each size, a press deals at once.
    for (button, dominoes) in [(2, 8), (1, 5)] {
        sleep(3_000).await;
        click(&document, &format!(".levels button:nth-child({button})"));
        sleep(0).await;
        assert_eq!(text(&document, ".dealing"), "");
        assert_eq!(all(&document, ".bone").len(), dominoes);
    }
    assert!(all(&document, "[role=alert]").is_empty());
    frame.remove();
}

async fn reload(frame: &Element, old: JsValue) -> JsValue {
    call(&get(&get(&old, "defaultView"), "location"), "reload", &[]);
    document_where(frame, |found| *found != old && dealt(found)).await
}

/// The fogged cells and the tags that show, in any order.
fn fog_shown(document: &JsValue) -> (Vec<String>, Vec<String>) {
    let mut fogged: Vec<String> = all(document, ".cell.fogged")
        .iter()
        .map(|cell| {
            let read = |name: &str| call(cell, "getAttribute", &[name.into()]).as_string();
            format!("{:?} {:?}", read("data-row"), read("data-col"))
        })
        .collect();
    let mut tags: Vec<String> = all(document, ".tag")
        .iter()
        .map(|tag| get(tag, "textContent").as_string().expect("text"))
        .collect();
    fogged.sort();
    tags.sort();
    (fogged, tags)
}

#[wasm_bindgen_test]
async fn the_worker_deals_world_boards_that_stay_fogged_across_reloads() {
    call(&storage(), "clear", &[]);
    let frame = visit();
    let document = document_where(&frame, dealt).await;
    click(&document, "button.adventure");
    sleep(50).await;
    click(&document, "button.node[data-board='catacombs-1']");
    let document = document_where(&frame, dealt).await;
    assert_eq!(all(&document, ".bone").len(), 5);
    assert!(!all(&document, ".cell.fogged").is_empty());

    // Set dominoes down until some fog lifts.
    let fresh = fog_shown(&document);
    let mut before = fresh.clone();
    for domino in 0..5 {
        let tray = format!(".tray button.bone[data-domino='{domino}']");
        key(&document, &tray, "ArrowRight");
        sleep(50).await;
        before = fog_shown(&document);
        if before.0.len() < fresh.0.len() {
            break;
        }
    }
    assert!(before.0.len() < fresh.0.len());
    let placed = all(&document, ".board .bone").len();

    // A reload comes back to the same board as it was left.
    let document = reload(&frame, document).await;
    assert_eq!(fog_shown(&document), before);
    assert_eq!(all(&document, ".board .bone").len(), placed);

    // So does a visit to the map, and a reload there stays on the map.
    click(&document, "button.to-map");
    sleep(50).await;
    click(&document, "button.node[data-board='catacombs-1']");
    sleep(50).await;
    assert_eq!(fog_shown(&document), before);
    click(&document, "button.to-map");
    call(
        &get(&get(&document, "defaultView"), "location"),
        "reload",
        &[],
    );
    let old = document;
    let document = document_where(&frame, |found| {
        *found != old && !all(found, "button.node").is_empty()
    })
    .await;
    assert!(all(&document, ".board").is_empty());
    assert!(all(&document, "[role=alert]").is_empty());
    frame.remove();
}

#[wasm_bindgen_test]
async fn the_worker_deals_a_run_that_survives_a_reload() {
    call(&storage(), "clear", &[]);
    let frame = visit();
    let document = document_where(&frame, dealt).await;
    click(&document, "button.run-mode");
    sleep(50).await;
    click(&document, "button.new-run");
    let document = document_where(&frame, |found| {
        !all(found, ".lifts").is_empty() && dealt(found)
    })
    .await;
    assert_eq!(all(&document, ".bone").len(), 5);
    key(&document, "button.bone[data-domino='0']", "ArrowRight");
    sleep(50).await;
    let before = (text(&document, ".seed"), text(&document, ".seed-code code"));
    let label = |document: &JsValue| {
        let bone = &all(document, ".board .bone")[0];
        call(bone, "getAttribute", &["aria-label".into()]).as_string()
    };
    let placed = label(&document);
    assert!(placed.is_some());

    let document = reload(&frame, document).await;
    assert_eq!(
        (text(&document, ".seed"), text(&document, ".seed-code code")),
        before
    );
    assert_eq!(label(&document), placed);
    assert!(all(&document, "[role=alert]").is_empty());
    frame.remove();
}

#[wasm_bindgen_test]
async fn a_link_to_a_room_opens_the_lobby() {
    call(&storage(), "clear", &[]);
    let frame = visit();
    let link = format!("/site/index.html?room={}", "0".repeat(32));
    frame.set_attribute("src", &link).expect("src");
    // Nothing serves rooms here, so it can only keep trying.
    document_where(&frame, |found| {
        text(found, ".link-state").contains("Lost the connection")
    })
    .await;
    frame.remove();
    // The other tests expect to start on a board.
    call(&storage(), "clear", &[]);
}
