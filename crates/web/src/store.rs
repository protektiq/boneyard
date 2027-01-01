//! The current game, kept in browser storage. Storage can be missing or
//! refused, and then the game simply is not kept.

use engine::SavedGame;
use leptos::wasm_bindgen::{JsCast, JsValue};
use leptos::web_sys::js_sys::{Function, Reflect, global};

const KEY: &str = "boneyard.game";

/// Calls a method of `localStorage`, read by name so that `web-sys` need not
/// be a direct dependency.
fn call(method: &str, first: &str, second: Option<&str>) -> Option<JsValue> {
    let storage = Reflect::get(&global(), &"localStorage".into()).ok()?;
    let method = Reflect::get(&storage, &method.into()).ok()?;
    let method = method.dyn_into::<Function>().ok()?;
    match second {
        Some(second) => method.call2(&storage, &first.into(), &second.into()),
        None => method.call1(&storage, &first.into()),
    }
    .ok()
}

/// The game left from last time. Nothing saved and a damaged save are the
/// same: there is no game to go back to.
pub fn load() -> Option<SavedGame> {
    let text = call("getItem", KEY, None)?.as_string()?;
    SavedGame::from_json(&text).ok()
}

pub fn save(game: &SavedGame) {
    // A full or forbidden store must not stop play.
    let _ = call("setItem", KEY, Some(&game.to_json()));
}
