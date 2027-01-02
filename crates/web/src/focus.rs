//! Keeping a keyboard player's place. A pressed button that leaves the page
//! takes focus with it, and Tab would then start again from the top.

use leptos::prelude::*;
use leptos::wasm_bindgen::{JsCast, JsValue};
use leptos::web_sys::HtmlElement;
use leptos::web_sys::js_sys::{Function, Object, Reflect};

/// Once the page has caught up, puts focus on the part `area` finds, if
/// nothing holds it. That part needs a `tabindex`.
pub fn keep(area: impl Fn() -> Option<HtmlElement> + 'static) {
    leptos::task::spawn_local(async move {
        leptos::task::tick().await;
        if let Some(area) = area() {
            claim(&area);
        }
    });
}

/// Read by name, which avoids turning on more of `web-sys`.
fn claim(area: &HtmlElement) -> Option<()> {
    let document = area.owner_document()?;
    let held = Reflect::get(&document, &"activeElement".into()).ok()?;
    let body = Reflect::get(&document, &"body".into()).ok()?;
    if !held.is_null() && held != body {
        return Some(());
    }
    let options = Object::new();
    Reflect::set(&options, &"preventScroll".into(), &JsValue::TRUE).ok()?;
    let focus = Reflect::get(area, &"focus".into()).ok()?;
    focus
        .dyn_into::<Function>()
        .ok()?
        .call1(area, &options)
        .ok()?;
    Some(())
}
