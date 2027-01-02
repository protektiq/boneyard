//! Asking the room service, and the page's address, which holds a room's link.
//! The browser's own objects are read by name, so that `web-sys` need not be a
//! direct dependency.

use engine::RoomReply;
use leptos::wasm_bindgen::{JsCast, JsValue};
use leptos::web_sys::js_sys::{Function, Object, Promise, Reflect, global};

/// How long, in milliseconds, before a request counts as lost.
const PATIENCE: u32 = 8_000;

fn get(of: &JsValue, name: &str) -> Option<JsValue> {
    Reflect::get(of, &name.into()).ok()
}

fn call(on: &JsValue, name: &str, args: &[&JsValue]) -> Option<JsValue> {
    let method = get(on, name)?.dyn_into::<Function>().ok()?;
    match args {
        [] => method.call0(on),
        [first] => method.call1(on, first),
        [first, second] => method.call2(on, first, second),
        [first, second, third, ..] => method.call3(on, first, second, third),
    }
    .ok()
}

fn set(on: &JsValue, name: &str, value: &JsValue) -> Option<bool> {
    Reflect::set(on, &name.into(), value).ok()
}

/// Sends a request to the room service. `None` means that no answer from it
/// arrived: the network, or something else at that address.
pub async fn ask(method: &str, url: &str, token: Option<&str>) -> Option<(u16, RoomReply)> {
    let window: JsValue = global().into();
    let options: JsValue = Object::new().into();
    set(&options, "method", &method.into())?;
    set(&options, "cache", &"no-store".into())?;
    if let Some(token) = token {
        let headers: JsValue = Object::new().into();
        set(&headers, "x-room-token", &token.into())?;
        set(&options, "headers", &headers)?;
    }
    // Without this, a connection that hangs would stop the asking for good.
    let signals = get(&window, "AbortSignal")?;
    if let Some(signal) = call(&signals, "timeout", &[&PATIENCE.into()]) {
        set(&options, "signal", &signal)?;
    }
    let sent = call(&window, "fetch", &[&url.into(), &options])?;
    let response = sent.dyn_into::<Promise>().ok()?.await.ok()?;
    let status = get(&response, "status")?.as_f64()? as u16;
    let body = call(&response, "text", &[])?;
    let text = body.dyn_into::<Promise>().ok()?.await.ok()?.as_string()?;
    Some((status, RoomReply::from_json(&text).ok()?))
}

/// The room the page's address names, if it names one.
pub fn linked_room() -> Option<String> {
    linked("room=")
}

/// The ghost the page's address names, if it names one.
pub fn linked_ghost() -> Option<String> {
    linked("ghost=")
}

fn linked(name: &str) -> Option<String> {
    let location = get(&global(), "location")?;
    let search = get(&location, "search")?.as_string()?;
    search
        .trim_start_matches('?')
        .split('&')
        .find_map(|pair| pair.strip_prefix(name))
        .filter(|id| !id.is_empty())
        .map(str::to_string)
}

/// The address that leads to a room.
pub fn link_to(id: &str) -> String {
    address("room", id)
}

/// The address that leads to the ghost made in a room.
pub fn ghost_link(id: &str) -> String {
    address("ghost", id)
}

fn address(name: &str, id: &str) -> String {
    let read = |name: &str| {
        let location = get(&global(), "location")?;
        get(&location, name)?.as_string()
    };
    let (origin, path) = (read("origin"), read("pathname"));
    format!(
        "{}{}?{name}={id}",
        origin.unwrap_or_default(),
        path.unwrap_or_default()
    )
}

/// Puts the room in the address bar, or takes out a room or ghost, without loading the page
/// again. A reload then comes back to the same place.
pub fn show_in_address(id: Option<&str>) {
    let address = match id {
        Some(id) => Some(format!("?room={id}")),
        None if linked_room().is_some() || linked_ghost().is_some() => {
            get(&global(), "location").and_then(|at| get(&at, "pathname")?.as_string())
        }
        None => return,
    };
    if let (Some(address), Some(history)) = (address, get(&global(), "history")) {
        // An address that cannot be changed only makes the link less handy.
        let _ = call(
            &history,
            "replaceState",
            &[&JsValue::NULL, &"".into(), &address.into()],
        );
    }
}

/// Puts text on the clipboard, and says whether it got there.
pub async fn copy(text: &str) -> bool {
    let write = async || -> Option<()> {
        let navigator = get(&global(), "navigator")?;
        let clipboard = get(&navigator, "clipboard")?;
        let written = call(&clipboard, "writeText", &[&text.into()])?;
        written.dyn_into::<Promise>().ok()?.await.ok()?;
        Some(())
    };
    write().await.is_some()
}
