//! What is kept in browser storage: games, progress, and where the player is.
//! Storage can be missing or refused, and then nothing is kept.

use engine::{Progress, SavedGame, SavedRun};
use leptos::wasm_bindgen::{JsCast, JsValue};
use leptos::web_sys::js_sys::{Function, Reflect, global};

/// The board of a size chosen at random.
pub const GAME: &str = "boneyard.game";

/// The run, whether being played or ended.
const RUN: &str = "boneyard.run";

/// `map`, `run`, `friend`, a world board's id, or empty for a random board.
const PLACE: &str = "boneyard.place";

const PROGRESS: &str = "boneyard.progress.catacombs";

/// `bone` while the bone dominoes are switched on.
const SET: &str = "boneyard.set";

/// The last room a seat was taken in.
const ROOM: &str = "boneyard.room";

/// The nickname last used.
const NAME: &str = "boneyard.name";

/// The key of the secret that holds a seat in a room.
fn seat_key(room: &str) -> String {
    format!("boneyard.seat.{room}")
}

pub fn seat(room: &str) -> Option<String> {
    read(&seat_key(room)).filter(|token| !token.is_empty())
}

pub fn save_seat(room: &str, token: &str) {
    write(&seat_key(room), token);
}

pub fn room() -> Option<String> {
    read(ROOM).filter(|id| !id.is_empty())
}

pub fn save_room(id: &str) {
    write(ROOM, id);
}

pub fn name() -> String {
    read(NAME).unwrap_or_default()
}

pub fn save_name(name: &str) {
    write(NAME, name);
}

/// The key of the game on one board of a world.
pub fn world_board(id: &str) -> String {
    format!("boneyard.board.{id}")
}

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

fn read(key: &str) -> Option<String> {
    call("getItem", key, None)?.as_string()
}

fn write(key: &str, value: &str) {
    // A full or forbidden store must not stop play.
    let _ = call("setItem", key, Some(value));
}

/// The game left from last time. Nothing saved and a damaged save are the
/// same: there is no game to go back to.
pub fn load(key: &str) -> Option<SavedGame> {
    SavedGame::from_json(&read(key)?).ok()
}

pub fn save(key: &str, game: &SavedGame) {
    write(key, &game.to_json());
}

/// The run left from last time, if there is a readable one.
pub fn run() -> Option<SavedRun> {
    SavedRun::from_json(&read(RUN)?).ok()
}

pub fn save_run(run: &SavedRun) {
    write(RUN, &run.to_json());
}

pub fn place() -> String {
    read(PLACE).unwrap_or_default()
}

pub fn save_place(place: &str) {
    write(PLACE, place);
}

/// Damaged progress is no progress.
pub fn progress() -> Progress {
    read(PROGRESS)
        .and_then(|text| Progress::from_json(&text).ok())
        .unwrap_or_default()
}

pub fn save_progress(progress: &Progress) {
    write(PROGRESS, &progress.to_json());
}

/// Whether the player last chose the bone dominoes.
pub fn bone_set() -> bool {
    read(SET).as_deref() == Some("bone")
}

pub fn save_bone_set(on: bool) {
    write(SET, if on { "bone" } else { "" });
}
