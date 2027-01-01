//! The hint button: a sentence, marked cells, mistakes first, and its price in
//! a run.
//!
//! Needs a WebDriver:
//! `CHROMEDRIVER=... cargo test -p web --target wasm32-unknown-unknown`

#![cfg(target_arch = "wasm32")]

use engine::{Difficulty, GENERATOR_VERSION, Game, Hint, generate};
use leptos::wasm_bindgen::JsValue;
use wasm_bindgen_test::{wasm_bindgen_test, wasm_bindgen_test_configure};

mod common;
use common::{all, call, get, number, open, open_run, sleep};

wasm_bindgen_test_configure!(run_in_browser);

async fn click(document: &JsValue, selector: &str) {
    call(&all(document, selector)[0], "click", &[]);
    sleep(20).await;
}

fn text(document: &JsValue, selector: &str) -> String {
    let found = all(document, selector);
    let text = get(&found[0], "textContent");
    text.as_string().expect("text")
}

#[wasm_bindgen_test]
async fn a_hint_speaks_marks_cells_and_pages_through_its_steps() {
    let (frame, document, _mounted) = open(360, Difficulty::Hard, 3);
    let puzzle = generate(3, Difficulty::Hard, GENERATOR_VERSION).expect("a board");
    let game = Game::new(puzzle.board, puzzle.dominoes);
    let Some(Hint::Deduce(steps)) = game.hint() else {
        panic!("a deduction");
    };
    assert!(all(&document, ".hint-cell").is_empty());

    click(&document, "button.hint").await;
    assert!(!text(&document, ".hint-panel p").is_empty());
    assert!(!all(&document, ".hint-cell").is_empty());
    let root = get(&document, "documentElement");
    assert!(number(&root, "scrollWidth") <= 360.0);

    if steps.len() > 1 {
        let first = text(&document, ".hint-panel p");
        let of = steps.len();
        assert_eq!(text(&document, ".hint-page"), format!("Step 1 of {of}"));
        click(&document, "button.hint-next").await;
        assert_eq!(text(&document, ".hint-page"), format!("Step 2 of {of}"));
        assert_ne!(text(&document, ".hint-panel p"), first);
        click(&document, "button.hint-back").await;
        assert_eq!(text(&document, ".hint-panel p"), first);
    }

    // A move puts the hint away.
    click(&document, "button.bone").await;
    click(&document, "button.reset").await;
    assert!(all(&document, ".hint-panel").is_empty());
    assert!(all(&document, ".hint-cell").is_empty());
    frame.remove();
}

/// Puts the first domino down somewhere that cannot be part of an answer.
async fn make_a_mistake(document: &JsValue, seed: u64) {
    let puzzle = generate(seed, Difficulty::Easy, GENERATOR_VERSION).expect("a board");
    let game = Game::new(puzzle.board, puzzle.dominoes);
    // The first arrow key takes a domino to its first free position.
    let (index, _) = (0..game.dominoes().len())
        .filter_map(|index| {
            let at = web::arrow_target(&game, index, engine::Direction::Right)?;
            let mut moved = game.clone();
            moved.place(index, at).ok()?;
            matches!(moved.hint(), Some(Hint::Lift(_))).then_some((index, at))
        })
        .next()
        .expect("some first position is wrong");
    let bone = &all(document, &format!("button.bone[data-domino='{index}']"))[0];
    let window = get(document, "defaultView");
    let constructor: leptos::web_sys::js_sys::Function =
        leptos::wasm_bindgen::JsCast::unchecked_into(get(&window, "KeyboardEvent"));
    let options = leptos::web_sys::js_sys::Object::new();
    for (key, value) in [
        ("key", JsValue::from("ArrowRight")),
        ("bubbles", JsValue::from(true)),
        ("cancelable", JsValue::from(true)),
    ] {
        leptos::web_sys::js_sys::Reflect::set(&options, &key.into(), &value).expect("settable");
    }
    let args = leptos::web_sys::js_sys::Array::of2(&"keydown".into(), &options);
    let event = leptos::web_sys::js_sys::Reflect::construct(&constructor, &args).expect("an event");
    call(bone, "dispatchEvent", &[event]);
    sleep(20).await;
}

#[wasm_bindgen_test]
async fn a_hint_points_to_a_mistake_first() {
    let (frame, document, _mounted) = open(360, Difficulty::Easy, 2);
    make_a_mistake(&document, 2).await;
    click(&document, "button.hint").await;
    assert!(text(&document, ".hint-panel p").starts_with("Mistake:"));
    assert_eq!(all(&document, ".board .bone.wrong").len(), 1);
    assert_eq!(all(&document, ".hint-cell").len(), 2);
    frame.remove();
}

#[wasm_bindgen_test]
async fn a_hint_in_a_run_costs_one_lift() {
    let (frame, document, _mounted) = open_run(2, &[]);
    click(&document, "button.run-mode").await;
    click(&document, "button.new-run").await;
    assert_eq!(text(&document, ".lifts"), "Lifts 10");
    assert_eq!(text(&document, "button.hint"), "Hint (1 lift)");
    click(&document, "button.hint").await;
    assert_eq!(text(&document, ".lifts"), "Lifts 9");
    // A second press while it shows is free.
    click(&document, "button.hint").await;
    assert_eq!(text(&document, ".lifts"), "Lifts 9");
    frame.remove();
}
