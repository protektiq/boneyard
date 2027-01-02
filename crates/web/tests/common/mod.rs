//! Mounts the app in a frame and reads it back.

// Each test file uses its own part of this.
#![allow(dead_code)]

use std::cell::{Cell, RefCell};
use std::future::poll_fn;
use std::rc::Rc;
use std::task::{Poll, Waker};
use std::time::Duration;

use engine::{Difficulty, SavedGame};
use leptos::prelude::*;
use leptos::wasm_bindgen::{JsCast, JsValue};
use leptos::web_sys::{Element, HtmlElement, js_sys};
use web::{App, STYLE};

// The frame's objects belong to another window, so they are read by name
// rather than cast to the types of this one.
pub fn get(of: &JsValue, name: &str) -> JsValue {
    js_sys::Reflect::get(of, &name.into()).expect("readable property")
}

pub fn call(on: &JsValue, name: &str, args: &[JsValue]) -> JsValue {
    let method: js_sys::Function = get(on, name).unchecked_into();
    let args: js_sys::Array = args.iter().collect();
    method.apply(on, &args).expect("method call")
}

pub fn number(of: &JsValue, name: &str) -> f64 {
    get(of, name).as_f64().expect("a number")
}

pub fn all(document: &JsValue, selector: &str) -> Vec<JsValue> {
    let found = call(document, "querySelectorAll", &[selector.into()]);
    js_sys::Array::from(&found).iter().collect()
}

pub fn rect(element: &JsValue) -> JsValue {
    call(element, "getBoundingClientRect", &[])
}

/// The page's own storage, where the app keeps the game.
pub fn storage() -> JsValue {
    get(&js_sys::global(), "localStorage")
}

/// Waits, so timers and other events can run.
pub async fn sleep(millis: u64) {
    let done = Rc::new(Cell::new(false));
    let waker = Rc::new(RefCell::new(None::<Waker>));
    let (fired, wake) = (done.clone(), waker.clone());
    set_timeout(
        move || {
            fired.set(true);
            if let Some(waker) = wake.borrow_mut().take() {
                waker.wake();
            }
        },
        Duration::from_millis(millis),
    );
    poll_fn(|context| {
        if done.get() {
            Poll::Ready(())
        } else {
            *waker.borrow_mut() = Some(context.waker().clone());
            Poll::Pending
        }
    })
    .await;
}

/// Mounts the app in a new frame of that width, with nothing saved.
pub fn open(width: u32, difficulty: Difficulty, seed: u64) -> (Element, JsValue, impl Sized) {
    call(&storage(), "clear", &[]);
    mount(width, difficulty, seed)
}

/// [`open`] with a game waiting in storage.
pub fn open_saved(width: u32, saved: &SavedGame) -> (Element, JsValue, impl Sized) {
    call(&storage(), "clear", &[]);
    let text = saved.to_json();
    call(
        &storage(),
        "setItem",
        &["boneyard.game".into(), text.into()],
    );
    mount(width, saved.puzzle.difficulty, saved.puzzle.seed)
}

/// [`open`] with these entries waiting in storage.
pub fn open_with(width: u32, entries: &[(&str, String)]) -> (Element, JsValue, impl Sized + use<>) {
    call(&storage(), "clear", &[]);
    for (key, value) in entries {
        call(
            &storage(),
            "setItem",
            &[(*key).into(), value.as_str().into()],
        );
    }
    mount(width, Difficulty::Easy, 1)
}

/// [`open_with`] at 360 px, where a new run is only `length` boards long.
pub fn open_run(length: u32, entries: &[(&str, String)]) -> (Element, JsValue, impl Sized + use<>) {
    call(&storage(), "clear", &[]);
    for (key, value) in entries {
        call(
            &storage(),
            "setItem",
            &[(*key).into(), value.as_str().into()],
        );
    }
    let (frame, inner, body) = blank(360);
    let mounted = leptos::mount::mount_to(body, move || {
        view! { <App seed=1 difficulty=Difficulty::Easy run_length=length/> }
    });
    (frame, inner, mounted)
}

/// Where `cargo run --example room_server` listens.
pub const ROOMS: &str = "http://127.0.0.1:8787/api/rooms";

/// A page at 360 px that talks to the local room service. `room` is the one a
/// link named. Storage is left as it is.
pub fn open_room(room: Option<String>) -> (Element, JsValue, impl Sized + use<>) {
    let (frame, inner, body) = blank(360);
    let mounted = leptos::mount::mount_to(body, move || {
        view! { <App seed=1 difficulty=Difficulty::Easy api=ROOMS room/> }
    });
    (frame, inner, mounted)
}

/// [`open_room`] for someone who followed a link to a ghost.
pub fn open_ghost(ghost: String) -> (Element, JsValue, impl Sized + use<>) {
    let (frame, inner, body) = blank(360);
    let ghost = Some(ghost);
    let mounted = leptos::mount::mount_to(body, move || {
        view! { <App seed=1 difficulty=Difficulty::Easy api=ROOMS ghost/> }
    });
    (frame, inner, mounted)
}

fn mount(width: u32, difficulty: Difficulty, seed: u64) -> (Element, JsValue, impl Sized + use<>) {
    let (frame, inner, body) = blank(width);
    let mounted = leptos::mount::mount_to(body, move || view! { <App seed difficulty/> });
    (frame, inner, mounted)
}

/// A new frame of that width with the stylesheet and an empty body.
fn blank(width: u32) -> (Element, JsValue, HtmlElement) {
    let frame: Element = document().create_element("iframe").expect("iframe");
    let style = format!("width:{width}px;height:2000px;border:0");
    frame.set_attribute("style", &style).expect("style");
    document()
        .body()
        .expect("body")
        .append_child(&frame)
        .expect("append");
    let inner = get(&frame, "contentDocument");
    call(&inner, "open", &[]);
    let page = format!(
        "<!doctype html><html lang=\"en\"><head><style>{STYLE}</style></head><body></body></html>"
    );
    call(&inner, "write", &[page.into()]);
    call(&inner, "close", &[]);
    let body: HtmlElement = get(&inner, "body").unchecked_into();
    (frame, inner, body)
}
