//! Lays the real page out in a browser. Each case mounts the app in a frame of
//! a given width, so the stylesheet sees that width as its viewport.
//!
//! Needs a WebDriver:
//! `CHROMEDRIVER=... cargo test -p web --target wasm32-unknown-unknown`

#![cfg(target_arch = "wasm32")]

use engine::{Difficulty, GENERATOR_VERSION, Puzzle, generate};
use leptos::prelude::*;
use leptos::wasm_bindgen::{JsCast, JsValue};
use leptos::web_sys::{Element, HtmlElement, js_sys};
use wasm_bindgen_test::{wasm_bindgen_test, wasm_bindgen_test_configure};
use web::{App, STYLE};

wasm_bindgen_test_configure!(run_in_browser);

const DIFFICULTIES: [Difficulty; 3] = [Difficulty::Easy, Difficulty::Medium, Difficulty::Hard];

// The frame's objects belong to another window, so they are read by name
// rather than cast to the types of this one.
fn get(of: &JsValue, name: &str) -> JsValue {
    js_sys::Reflect::get(of, &name.into()).expect("readable property")
}

fn call(on: &JsValue, name: &str, args: &[JsValue]) -> JsValue {
    let method: js_sys::Function = get(on, name).unchecked_into();
    let args: js_sys::Array = args.iter().collect();
    method.apply(on, &args).expect("method call")
}

fn number(of: &JsValue, name: &str) -> f64 {
    get(of, name).as_f64().expect("a number")
}

fn all(document: &JsValue, selector: &str) -> Vec<JsValue> {
    let found = call(document, "querySelectorAll", &[selector.into()]);
    js_sys::Array::from(&found).iter().collect()
}

fn rect(element: &JsValue) -> JsValue {
    call(element, "getBoundingClientRect", &[])
}

/// A seed whose board is as wide as that difficulty allows.
fn widest(difficulty: Difficulty) -> u64 {
    let columns = |puzzle: &Puzzle| {
        let cells = puzzle.board.regions().iter().flat_map(|r| &r.cells);
        cells.map(|cell| cell.col).max().unwrap_or(0) + 1
    };
    let limit = match difficulty {
        Difficulty::Easy => 4,
        Difficulty::Medium => 5,
        Difficulty::Hard => 7,
    };
    (0..200)
        .find(|&seed| {
            columns(&generate(seed, difficulty, GENERATOR_VERSION).expect("a board")) == limit
        })
        .expect("a seed that uses every column")
}

/// Mounts the app in a new frame of that width.
fn open(width: u32, difficulty: Difficulty, seed: u64) -> (Element, JsValue, impl Sized) {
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

fn check(width: u32, difficulty: Difficulty, seed: u64) {
    let puzzle = generate(seed, difficulty, GENERATOR_VERSION).expect("a board");
    let cells: usize = puzzle.board.regions().iter().map(|r| r.cells.len()).sum();
    let rules = puzzle.board.regions().iter().filter(|r| r.rule.is_some());
    let case = format!("{difficulty:?} seed {seed} at {width} px");

    let (frame, inner, mounted) = open(width, difficulty, seed);

    let root = get(&inner, "documentElement");
    assert_eq!(number(&root, "clientWidth"), f64::from(width), "{case}");
    assert!(
        number(&root, "scrollWidth") <= f64::from(width),
        "{case}: the page is {} px wide",
        number(&root, "scrollWidth")
    );

    let footer = get(&all(&inner, "footer")[0], "textContent");
    let footer = footer.as_string().expect("text");
    assert!(footer.contains(engine::version()), "{case}: {footer}");

    assert_eq!(all(&inner, ".cell").len(), cells, "{case}");
    assert_eq!(all(&inner, ".tag").len(), rules.count(), "{case}");
    assert_eq!(
        all(&inner, ".domino").len(),
        puzzle.dominoes.len(),
        "{case}"
    );

    // Each tag is filled with the color of the cell it hangs on, up and to the
    // left of its middle.
    let window = get(&inner, "defaultView");
    let style = |element: &JsValue, name: &str| {
        let computed = call(&window, "getComputedStyle", std::slice::from_ref(element));
        get(&computed, name)
    };
    for tag in all(&inner, ".tag") {
        let rect = rect(&tag);
        let x = number(&rect, "left") + number(&rect, "width") / 2.0 - 20.0;
        let y = number(&rect, "top") + number(&rect, "height") / 2.0 - 20.0;
        let cell = call(&inner, "elementFromPoint", &[x.into(), y.into()]);
        assert_eq!(
            style(&tag, "backgroundColor"),
            style(&cell, "fill"),
            "{case}"
        );
    }

    // Nothing is cut off, even where it would not cause scrolling.
    for element in all(&inner, ".cell, .tag, .domino, button, h1") {
        let rect = rect(&element);
        assert!(number(&rect, "width") > 0.0, "{case}: something is hidden");
        assert!(number(&rect, "left") >= 0.0, "{case}: cut off on the left");
        assert!(
            number(&rect, "right") <= f64::from(width),
            "{case}: cut off on the right"
        );
    }
    // Cells stay square and large enough to aim at.
    for cell in all(&inner, ".cell") {
        let rect = rect(&cell);
        let (w, h) = (number(&rect, "width"), number(&rect, "height"));
        assert!((w - h).abs() < 0.5, "{case}: a cell is {w} by {h}");
        assert!(w >= 40.0, "{case}: a cell is only {w} px");
    }

    drop(mounted);
    frame.remove();
}

#[wasm_bindgen_test]
fn every_size_fits_a_phone() {
    for difficulty in DIFFICULTIES {
        for seed in [widest(difficulty), 1, 2, 3] {
            check(360, difficulty, seed);
        }
    }
}

#[wasm_bindgen_test]
fn every_size_fits_a_desktop() {
    for difficulty in DIFFICULTIES {
        for seed in [widest(difficulty), 1, 2, 3] {
            check(1280, difficulty, seed);
        }
    }
}

#[wasm_bindgen_test]
async fn a_size_button_deals_a_board_of_that_size() {
    let (frame, inner, mounted) = open(360, Difficulty::Easy, 1);
    for (button, dominoes) in [(1, 8), (2, 14), (0, 5)] {
        call(&all(&inner, "button")[button], "click", &[]);
        leptos::task::tick().await;
        assert_eq!(all(&inner, ".domino").len(), dominoes);
        let pressed = all(&inner, "button[aria-pressed=true]");
        assert_eq!(pressed.len(), 1);
        assert_eq!(pressed[0], all(&inner, "button")[button]);
    }
    drop(mounted);
    frame.remove();
}
