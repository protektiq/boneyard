//! Getting boards: a Web Worker generates them, so the page never waits, and
//! one of each difficulty is kept ready.

use engine::{Difficulty, GENERATOR_VERSION, SavedGame, World, generate, run_boards};
use leptos::wasm_bindgen::closure::Closure;
use leptos::wasm_bindgen::{JsCast, JsValue};
use leptos::web_sys::js_sys::{Array, Function, Reflect, global};

pub const LEVELS: [Difficulty; 3] = [Difficulty::Easy, Difficulty::Medium, Difficulty::Hard];

/// What the worker says once it is listening. Anything sent to it before that
/// would be lost.
const READY: &str = "ready";

pub fn name(level: Difficulty) -> &'static str {
    match level {
        Difficulty::Easy => "Easy",
        Difficulty::Medium => "Medium",
        Difficulty::Hard => "Hard",
    }
}

/// What starts a request for a world's board, and the answer to it.
const WORLD: &str = "world ";

/// What starts a request for a run's board, and the answer to it.
const RUN: &str = "run ";

/// Asks for a run's board, by its number from 1.
pub fn run_request(version: u32, seed: u64, number: u32) -> String {
    format!("{RUN}{version} {seed} {number}")
}

/// A run's board as dealt. The boss can take seconds.
pub fn run_board(version: u32, seed: u64, number: u32) -> Option<SavedGame> {
    let boards = run_boards(seed, version).ok()?;
    let entry = boards.get(usize::try_from(number.checked_sub(1)?).ok()?)?;
    Some(entry.build().ok()?.saved())
}

/// What starts a request for a room's board, and the answer to it.
const ROOM: &str = "room ";

/// Asks for the board a room names.
pub fn room_request(version: u32, level: Difficulty, seed: u64) -> String {
    format!("{ROOM}{version} {} {seed}", name(level))
}

/// Asks for a room's board that is one of the world's.
pub fn room_world_request(id: &str) -> String {
    format!("{ROOM}{WORLD}{id}")
}

/// The board a room's request asks for.
pub fn room_board(request: &str) -> Option<SavedGame> {
    let wanted = request.strip_prefix(ROOM)?;
    if let Some(id) = wanted.strip_prefix(WORLD) {
        return world_game(id);
    }
    let mut parts = wanted.split(' ');
    let version = parts.next()?.parse().ok()?;
    let level = parts.next()?;
    let level = LEVELS.into_iter().find(|&known| name(known) == level)?;
    let seed = parts.next()?.parse().ok()?;
    Some(SavedGame::new(generate(seed, level, version).ok()?))
}

/// Asks for a board.
fn request(level: Difficulty, seed: u64) -> String {
    format!("{} {seed}", name(level))
}

/// The world there is.
pub fn catacombs() -> World {
    World::from_json(include_str!("../../../content/catacombs.json"))
        .expect("the engine's tests read this file")
}

/// A new game on a world's board, in its fog.
pub fn world_game(id: &str) -> Option<SavedGame> {
    let built = catacombs().board(id)?.build().ok()?;
    Some(SavedGame::fogged(built.puzzle))
}

/// A new game on the board that a level and seed give.
pub fn new_game(level: Difficulty, seed: u64) -> Option<SavedGame> {
    // The current generator version always builds.
    let puzzle = generate(seed, level, GENERATOR_VERSION).ok()?;
    Some(SavedGame::new(puzzle))
}

/// The game a request asks for, as text.
fn answer(request: &str) -> Option<String> {
    if let Some(id) = request.strip_prefix(WORLD) {
        return Some(format!("{request}\n{}", world_game(id)?.to_json()));
    }
    if let Some(wanted) = request.strip_prefix(RUN) {
        let mut parts = wanted.split(' ');
        let version = parts.next()?.parse().ok()?;
        let seed = parts.next()?.parse().ok()?;
        let number = parts.next()?.parse().ok()?;
        let board = run_board(version, seed, number)?;
        return Some(format!("{request}\n{}", board.to_json()));
    }
    if request.starts_with(ROOM) {
        return Some(format!("{request}\n{}", room_board(request)?.to_json()));
    }
    let (level, seed) = request.split_once(' ')?;
    let level = LEVELS.into_iter().find(|&known| name(known) == level)?;
    Some(new_game(level, seed.parse().ok()?)?.to_json())
}

/// The boards in hand. One board of each difficulty is always either here or
/// on its way, so each board taken from here must be asked for again.
#[derive(Default)]
pub struct Pool {
    ready: [Option<SavedGame>; 3],
    wanted: Option<Difficulty>,
}

impl Pool {
    /// The difficulty a player is waiting for.
    pub fn wanted(&self) -> Option<Difficulty> {
        self.wanted
    }

    /// A player asks for a board. Returns it if one is ready, and otherwise
    /// remembers to hand over the next one.
    pub fn take(&mut self, level: Difficulty) -> Option<SavedGame> {
        let ready = self.ready[level as usize].take();
        self.wanted = ready.is_none().then_some(level);
        ready
    }

    /// The player has gone elsewhere, and is no longer waiting.
    pub fn leave(&mut self) {
        self.wanted = None;
    }

    /// A board has been made. Returns it if a player is waiting for it, and
    /// otherwise keeps it.
    pub fn arrived(&mut self, board: SavedGame) -> Option<SavedGame> {
        let level = board.puzzle.difficulty;
        if self.wanted == Some(level) {
            self.wanted = None;
            return Some(board);
        }
        self.ready[level as usize] = Some(board);
        None
    }
}

/// What the page hears from its worker.
pub enum News {
    Ready,
    Board(Box<SavedGame>),
    /// A world's board, by its id.
    World(String, Box<SavedGame>),
    /// A run's board, by the request for it.
    Run(String, Box<SavedGame>),
    /// A room's board, by the request for it.
    Room(String, Box<SavedGame>),
    /// The worker cannot be used.
    Failed,
}

/// The page's end of the worker. It is read and called by name, so that
/// `web-sys` need not be a direct dependency.
#[derive(Clone)]
pub struct Worker(JsValue);

fn set(on: &JsValue, name: &str, value: &JsValue) -> bool {
    Reflect::set(on, &name.into(), value).unwrap_or(false)
}

fn post(on: &JsValue, message: &str) -> bool {
    let send = Reflect::get(on, &"postMessage".into()).ok();
    send.and_then(|send| send.dyn_into::<Function>().ok())
        .is_some_and(|send| send.call1(on, &message.into()).is_ok())
}

fn text_of(event: &JsValue) -> Option<String> {
    Reflect::get(event, &"data".into()).ok()?.as_string()
}

/// What an answer from the worker says.
fn heard(text: &str) -> News {
    if text == READY {
        return News::Ready;
    }
    let (head, json) = match text.split_once('\n') {
        Some((head, json)) => (Some(head), json),
        None => (None, text),
    };
    let Ok(board) = SavedGame::from_json(json) else {
        return News::Failed;
    };
    let board = Box::new(board);
    match head {
        None => News::Board(board),
        Some(head) => match head.strip_prefix(WORLD) {
            Some(id) => News::World(id.to_string(), board),
            None if head.starts_with(ROOM) => News::Room(head.to_string(), board),
            None => News::Run(head.to_string(), board),
        },
    }
}

impl Worker {
    /// Starts the worker script at `url`. The page keeps it for as long as it
    /// is open, so its listeners are never dropped.
    pub fn start(url: &str, hear: impl Fn(News) + Clone + 'static) -> Option<Worker> {
        let class = Reflect::get(&global(), &"Worker".into()).ok()?;
        let class = class.dyn_into::<Function>().ok()?;
        let worker = Reflect::construct(&class, &Array::of1(&url.into())).ok()?;

        let failed = hear.clone();
        let onerror = Closure::<dyn Fn(JsValue)>::new(move |_| failed(News::Failed));
        let onmessage = Closure::<dyn Fn(JsValue)>::new(move |event| {
            hear(text_of(&event).map_or(News::Failed, |text| heard(&text)));
        });
        set(&worker, "onerror", &onerror.into_js_value());
        set(&worker, "onmessage", &onmessage.into_js_value());
        Some(Worker(worker))
    }

    pub fn ask(&self, level: Difficulty, seed: u64) {
        // A worker that cannot be reached reports it through `onerror`.
        post(&self.0, &request(level, seed));
    }

    /// Sends a request for a run's or a room's board.
    pub fn ask_for(&self, request: &str) {
        post(&self.0, request);
    }

    pub fn ask_world(&self, id: &str) {
        post(&self.0, &format!("{WORLD}{id}"));
    }
}

/// The worker's side: answer each request with a board.
pub fn serve() {
    let scope: JsValue = global().into();
    let reply = scope.clone();
    let onmessage = Closure::<dyn Fn(JsValue)>::new(move |event| {
        if let Some(board) = text_of(&event).and_then(|request| answer(&request)) {
            post(&reply, &board);
        }
    });
    set(&scope, "onmessage", &onmessage.into_js_value());
    post(&scope, READY);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn board(level: Difficulty, seed: u64) -> SavedGame {
        new_game(level, seed).expect("a board")
    }

    #[test]
    fn a_request_is_answered_with_that_board() {
        for level in LEVELS {
            let text = answer(&request(level, u64::MAX)).expect("an answer");
            assert_eq!(SavedGame::from_json(&text), Ok(board(level, u64::MAX)));
        }
        for bad in ["", "Easy", "Easy x", "Fiendish 1", "world nowhere"] {
            assert_eq!(answer(bad), None, "{bad}");
        }
    }

    #[test]
    fn a_world_request_is_answered_with_that_board() {
        let text = answer("world catacombs-1").expect("an answer");
        let (head, json) = text.split_once('\n').expect("two parts");
        assert_eq!(head, "world catacombs-1");
        let game = SavedGame::from_json(json).expect("a game");
        assert!(catacombs().boards[0].made(&game.puzzle));
        assert!(!game.history.game().is_revealed(0) || !game.history.game().is_revealed(1));
    }

    #[test]
    fn a_run_request_is_answered_with_that_board() {
        let request = run_request(GENERATOR_VERSION, 5, 2);
        let text = answer(&request).expect("an answer");
        let (head, json) = text.split_once('\n').expect("two parts");
        assert_eq!(head, request);
        assert_eq!(
            SavedGame::from_json(json).ok(),
            run_board(GENERATOR_VERSION, 5, 2)
        );
        for bad in ["run ", "run 2 5", "run 2 5 0", "run 2 5 9", "run 1 5 1"] {
            assert_eq!(answer(bad), None, "{bad}");
        }
    }

    #[test]
    fn a_room_request_is_answered_with_that_board() {
        let request = room_request(GENERATOR_VERSION, Difficulty::Medium, 9);
        let text = answer(&request).expect("an answer");
        let (head, json) = text.split_once('\n').expect("two parts");
        assert_eq!(head, request);
        assert_eq!(SavedGame::from_json(json), Ok(board(Difficulty::Medium, 9)));
        assert!(matches!(heard(&text), News::Room(..)));
        for bad in [
            "room ",
            "room 2 Easy",
            "room 2 Fiendish 1",
            "room 99 Easy 1",
        ] {
            assert_eq!(answer(bad), None, "{bad}");
        }
    }

    #[test]
    fn a_room_on_a_world_board_is_answered_with_that_board() {
        let request = room_world_request("catacombs-1");
        let text = answer(&request).expect("an answer");
        let (head, json) = text.split_once('\n').expect("two parts");
        assert_eq!(head, request);
        assert_eq!(SavedGame::from_json(json).ok(), world_game("catacombs-1"));
        assert!(matches!(heard(&text), News::Room(..)));
        assert_eq!(answer("room world nowhere"), None);
    }

    #[test]
    fn a_player_who_leaves_is_not_handed_a_board() {
        let mut pool = Pool::default();
        assert_eq!(pool.take(Difficulty::Easy), None);
        pool.leave();
        assert_eq!(pool.arrived(board(Difficulty::Easy, 1)), None);
    }

    #[test]
    fn a_ready_board_is_taken_once() {
        let mut pool = Pool::default();
        assert_eq!(pool.arrived(board(Difficulty::Easy, 1)), None);
        assert_eq!(
            pool.take(Difficulty::Easy),
            Some(board(Difficulty::Easy, 1))
        );
        assert_eq!(pool.wanted(), None);
        assert_eq!(pool.take(Difficulty::Easy), None);
        assert_eq!(pool.wanted(), Some(Difficulty::Easy));
    }

    #[test]
    fn a_waiting_player_gets_the_board_they_asked_for_last() {
        let mut pool = Pool::default();
        assert_eq!(pool.take(Difficulty::Hard), None);
        assert_eq!(pool.take(Difficulty::Medium), None);
        // Hard is no longer wanted, so it is kept.
        assert_eq!(pool.arrived(board(Difficulty::Hard, 1)), None);
        let medium = board(Difficulty::Medium, 1);
        assert_eq!(pool.arrived(medium.clone()), Some(medium));
        assert_eq!(pool.wanted(), None);
        assert!(pool.take(Difficulty::Hard).is_some());
    }
}
