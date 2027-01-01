//! Lays the real page out in a browser. Each case mounts the app in a frame of
//! a given width, so the stylesheet sees that width as its viewport.
//!
//! Needs a WebDriver:
//! `CHROMEDRIVER=... cargo test -p web --target wasm32-unknown-unknown`

#![cfg(target_arch = "wasm32")]

use engine::{Difficulty, GENERATOR_VERSION, Puzzle, SavedGame, generate};
use leptos::wasm_bindgen::JsValue;
use wasm_bindgen_test::{wasm_bindgen_test, wasm_bindgen_test_configure};

mod common;
use common::{all, call, get, number, open, open_saved, rect};

wasm_bindgen_test_configure!(run_in_browser);

const DIFFICULTIES: [Difficulty; 3] = [Difficulty::Easy, Difficulty::Medium, Difficulty::Hard];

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

#[wasm_bindgen_test]
async fn an_upright_domino_on_the_board_is_two_cells_long() {
    let puzzle = generate(1, Difficulty::Easy, GENERATOR_VERSION).expect("a board");
    // The solution has dominoes both ways up.
    let mut saved = SavedGame::new(puzzle);
    let upright = (saved.puzzle.solution.iter())
        .find_map(|placement| {
            let [(a, _), (b, _)] = placement.halves();
            (a.col == b.col).then(|| a.min(b))
        })
        .expect("an upright placement");
    saved
        .history
        .act(|game| {
            game.rotate(0)?;
            game.place(0, upright)
        })
        .expect("fits");
    let (frame, inner, mounted) = open_saved(360, &saved);

    let size = |selector: &str| {
        let rect = rect(&all(&inner, selector)[0]);
        (number(&rect, "width"), number(&rect, "height"))
    };
    let (cell, _) = size(".cell");
    let (width, height) = size(".board .domino");
    assert!((height - (2.0 * cell - 6.0)).abs() < 1.0, "{height} long");
    assert!((width - (cell - 3.0)).abs() < 1.0, "{width} wide");

    drop(mounted);
    frame.remove();
}
