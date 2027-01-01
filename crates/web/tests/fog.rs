//! Fog on screen: what a hidden region shows, and what happens as it is
//! revealed.
//!
//! Needs a WebDriver:
//! `CHROMEDRIVER=... cargo test -p web --target wasm32-unknown-unknown`

#![cfg(target_arch = "wasm32")]

use engine::{
    Board, Difficulty, Direction, Fog, GENERATOR_VERSION, Game, History, Puzzle, SavedGame,
    generate,
};
use leptos::wasm_bindgen::{JsCast, JsValue};
use leptos::web_sys::js_sys;
use wasm_bindgen_test::{wasm_bindgen_test, wasm_bindgen_test_configure};
use web::arrow_target;

mod common;
use common::{all, call, get, open_saved};

wasm_bindgen_test_configure!(run_in_browser);

const LEVELS: [Difficulty; 3] = [Difficulty::Easy, Difficulty::Medium, Difficulty::Hard];

fn puzzle(difficulty: Difficulty) -> Puzzle {
    generate(7, difficulty, GENERATOR_VERSION).expect("a board")
}

/// The same game with every hidden rule taken away. The solution still solves
/// it, so it can be saved and loaded.
fn without_hidden_rules(saved: &SavedGame) -> SavedGame {
    let game = saved.history.game();
    let mut regions = saved.puzzle.board.regions().to_vec();
    let mut lit = Vec::new();
    for (number, region) in regions.iter_mut().enumerate() {
        if game.is_revealed(number) {
            lit.push(number);
        } else {
            region.rule = None;
        }
    }
    let mut puzzle = saved.puzzle.clone();
    puzzle.board = Board::new(regions).expect("the same cells");
    let game = Game::fogged(
        puzzle.board.clone(),
        puzzle.dominoes.clone(),
        &Fog::new(lit),
    );
    SavedGame {
        puzzle,
        history: History::new(game),
        started: false,
        elapsed_ms: 0,
    }
}

fn html(document: &JsValue) -> String {
    let body = get(document, "body");
    get(&body, "innerHTML").as_string().expect("text")
}

fn attribute(element: &JsValue, name: &str) -> String {
    call(element, "getAttribute", &[name.into()])
        .as_string()
        .unwrap_or_default()
}

/// The labels of the tags that show, in page order.
fn tag_labels(document: &JsValue) -> Vec<String> {
    all(document, ".tag")
        .iter()
        .map(|tag| attribute(tag, "aria-label"))
        .collect()
}

/// How many regions show a rule, by the engine's account.
fn rules_showing(game: &Game) -> usize {
    (0..game.board().regions().len())
        .filter(|&region| game.visible_rule(region).is_some())
        .count()
}

fn hidden_cells(game: &Game) -> usize {
    (game.board().regions().iter().enumerate())
        .filter(|&(region, _)| !game.is_revealed(region))
        .map(|(_, region)| region.cells.len())
        .sum()
}

async fn tick() {
    leptos::task::tick().await;
    leptos::task::tick().await;
}

async fn key(document: &JsValue, index: usize, key: &str) {
    let window = get(document, "defaultView");
    let constructor: js_sys::Function = get(&window, "KeyboardEvent").unchecked_into();
    let options = js_sys::Object::new();
    for (name, value) in [("key", JsValue::from(key)), ("bubbles", true.into())] {
        js_sys::Reflect::set(&options, &name.into(), &value).expect("settable");
    }
    let args = js_sys::Array::of2(&"keydown".into(), &options);
    let event = js_sys::Reflect::construct(&constructor, &args).expect("an event");
    let bone = all(document, &format!("button.bone[data-domino='{index}']"));
    call(&bone[0], "dispatchEvent", &[event]);
    tick().await;
}

#[wasm_bindgen_test]
async fn a_hidden_rule_appears_nowhere_in_the_page() {
    for difficulty in LEVELS {
        let saved = SavedGame::fogged(puzzle(difficulty));
        let other = without_hidden_rules(&saved);
        assert_ne!(other.puzzle.board, saved.puzzle.board);

        let (first_frame, document, first) = open_saved(360, &saved);
        tick().await;
        let shown = html(&document);
        let game = saved.history.game();
        assert_eq!(all(&document, ".tag").len(), rules_showing(game));
        assert_eq!(all(&document, ".cell.fogged").len(), hidden_cells(game));
        // A screen reader is told where the fog is.
        let fogged = all(&document, "[aria-label^='Hidden rule: row ']");
        assert_eq!(
            fogged.len(),
            (0..game.board().regions().len())
                .filter(|&region| !game.is_revealed(region))
                .count()
        );
        drop(first);
        first_frame.remove();

        // Text, labels, and every other attribute are the same whatever the
        // hidden rules are.
        let (second_frame, document, second) = open_saved(360, &other);
        tick().await;
        assert_eq!(html(&document), shown, "{difficulty:?}");
        drop(second);
        second_frame.remove();
    }
}

#[wasm_bindgen_test]
async fn a_revealed_rule_appears_and_stays() {
    let saved = SavedGame::fogged(puzzle(Difficulty::Medium));
    let mut game = saved.history.game().clone();
    let (frame, document, _mounted) = open_saved(360, &saved);
    tick().await;
    let before = tag_labels(&document);
    // Nothing is lifting on a board that has just been shown.
    assert!(all(&document, ".mist").is_empty());

    let at = arrow_target(&game, 0, Direction::Right).expect("a free position");
    let fogged = hidden_cells(&game);
    game.place(0, at).expect("fits");
    assert!(hidden_cells(&game) < fogged, "the move should reveal");
    key(&document, 0, "ArrowRight").await;

    let after = tag_labels(&document);
    assert_eq!(after.len(), rules_showing(&game));
    assert_eq!(all(&document, ".cell.fogged").len(), hidden_cells(&game));
    assert_eq!(all(&document, ".mist").len(), fogged - hidden_cells(&game));
    let said = all(&document, "p.said");
    let said = get(&said[0], "textContent").as_string().expect("text");
    // A tag's label also says when its region is full, which is not news here.
    let bare = |label: &String| {
        label
            .trim_end_matches(", met")
            .trim_end_matches(", broken")
            .to_string()
    };
    let before: Vec<String> = before.iter().map(bare).collect();
    let new: Vec<String> = (after.iter().map(bare))
        .filter(|label| !before.contains(label))
        .collect();
    assert!(!new.is_empty(), "the move should show a new rule");
    for label in new {
        assert!(
            said.contains(&format!("Revealed: {label}")),
            "{said} should mention {label}"
        );
    }

    // The effect plays, unless the player asks for less motion.
    let window = get(&document, "defaultView");
    let query = call(
        &window,
        "matchMedia",
        &["(prefers-reduced-motion: reduce)".into()],
    );
    let reduced = get(&query, "matches").as_bool().expect("a bool");
    let mist = all(&document, ".mist");
    let style = call(&window, "getComputedStyle", &[mist[0].clone()]);
    let name = get(&style, "animationName").as_string().expect("text");
    assert_eq!(name, if reduced { "none" } else { "lift" });
    if reduced {
        assert_eq!(get(&style, "opacity").as_string().expect("text"), "0");
    }

    // Undo takes the domino back and leaves the rules showing.
    let undo = all(&document, "button.undo");
    call(&undo[0], "click", &[]);
    tick().await;
    assert!(all(&document, ".board .bone").is_empty());
    assert_eq!(tag_labels(&document).len(), after.len());
    assert_eq!(all(&document, ".cell.fogged").len(), hidden_cells(&game));
    frame.remove();
}
