//! Mounts the app in a frame and reads it back.

use engine::Difficulty;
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

/// Mounts the app in a new frame of that width.
pub fn open(width: u32, difficulty: Difficulty, seed: u64) -> (Element, JsValue, impl Sized) {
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
    let mounted = leptos::mount::mount_to(body, move || view! { <App seed difficulty/> });
    (frame, inner, mounted)
}
