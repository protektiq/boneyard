//! The Catacombs map: which boards can be opened, and what is kept.
//!
//! Needs a WebDriver:
//! `CHROMEDRIVER=... cargo test -p web --target wasm32-unknown-unknown`

#![cfg(target_arch = "wasm32")]

use engine::{Direction, Progress, SavedGame, World};
use leptos::wasm_bindgen::{JsCast, JsValue};
use leptos::web_sys::js_sys;
use wasm_bindgen_test::{wasm_bindgen_test, wasm_bindgen_test_configure};

mod common;
use common::{all, call, get, number, open, open_with, rect, sleep, storage};

wasm_bindgen_test_configure!(run_in_browser);

const PROGRESS: &str = "boneyard.progress.catacombs";
const PLACE: &str = "boneyard.place";

fn catacombs() -> World {
    World::from_json(include_str!("../../../content/catacombs.json")).expect("a world")
}

fn solved(ids: &[&str]) -> String {
    let world = catacombs();
    let mut progress = Progress::default();
    for id in ids {
        assert!(progress.record(&world, id), "{id}");
    }
    progress.to_json()
}

async fn click(document: &JsValue, selector: &str) {
    call(&all(document, selector)[0], "click", &[]);
    sleep(20).await;
}

fn node(id: &str) -> String {
    format!("button.node[data-board='catacombs-{id}']")
}

fn label(document: &JsValue, selector: &str) -> String {
    call(
        &all(document, selector)[0],
        "getAttribute",
        &["aria-label".into()],
    )
    .as_string()
    .expect("a label")
}

/// Each node's label, in page order.
fn nodes(document: &JsValue) -> Vec<String> {
    all(document, "button.node")
        .iter()
        .map(|node| {
            call(node, "getAttribute", &["aria-label".into()])
                .as_string()
                .expect("a label")
        })
        .collect()
}

#[wasm_bindgen_test]
async fn only_open_boards_can_be_opened() {
    let (frame, document, _mounted) = open(360, engine::Difficulty::Easy, 1);
    click(&document, "button.adventure").await;
    assert_eq!(
        nodes(&document),
        [
            "Board 1, open",
            "Board 2, locked",
            "Board 3, locked",
            "Board 4, locked",
            "Board 5, locked",
            "Board 6, locked",
            "The boss, locked",
        ]
    );
    for id in ["2", "3", "4", "5", "6", "boss"] {
        click(&document, &node(id)).await;
        assert!(all(&document, ".board").is_empty(), "{id} opened");
    }
    click(&document, &node("1")).await;
    assert_eq!(all(&document, ".bone").len(), 5);
    assert!(!all(&document, ".cell.fogged").is_empty());
    frame.remove();
}

/// The first board with every domino down but the last, which is turned to
/// face the way it goes.
fn one_move_left() -> SavedGame {
    let puzzle = catacombs().boards[0].build().expect("a board").puzzle;
    let mut saved = SavedGame::fogged(puzzle.clone());
    let last = puzzle.dominoes.len() - 1;
    for index in 0..=last {
        let domino = puzzle.dominoes[index];
        let (a, x, b) = puzzle
            .solution
            .iter()
            .find_map(|placement| {
                let [(a, x), (b, y)] = placement.halves();
                let same = |u, v| (domino.first(), domino.second()) == (u, v);
                if same(x, y) {
                    Some((a, x, b))
                } else if same(y, x) {
                    Some((b, y, a))
                } else {
                    None
                }
            })
            .expect("in the solution");
        assert_eq!(x, domino.first());
        let facing = if a.row == b.row {
            if b.col > a.col {
                Direction::Right
            } else {
                Direction::Left
            }
        } else if b.row > a.row {
            Direction::Down
        } else {
            Direction::Up
        };
        saved
            .history
            .act(|game| {
                while game.facing(index) != Some(facing) {
                    game.rotate(index)?;
                }
                if index < last {
                    game.place(index, a)?;
                }
                Ok(())
            })
            .expect("a legal move");
    }
    saved
}

async fn place_last(document: &JsValue, index: usize) {
    let window = get(document, "defaultView");
    let constructor: js_sys::Function = get(&window, "KeyboardEvent").unchecked_into();
    let options = js_sys::Object::new();
    for (name, value) in [
        ("key", JsValue::from("ArrowRight")),
        ("bubbles", true.into()),
    ] {
        js_sys::Reflect::set(&options, &name.into(), &value).expect("settable");
    }
    let args = js_sys::Array::of2(&"keydown".into(), &options);
    let event = js_sys::Reflect::construct(&constructor, &args).expect("an event");
    let bone = all(document, &format!("button.bone[data-domino='{index}']"));
    call(&bone[0], "dispatchEvent", &[event]);
    sleep(20).await;
}

#[wasm_bindgen_test]
async fn solving_a_board_opens_the_next_and_is_kept() {
    let saved = one_move_left();
    let last = saved.puzzle.dominoes.len() - 1;
    let (frame, document, mounted) = open_with(
        360,
        &[
            ("boneyard.board.catacombs-1", saved.to_json()),
            (PLACE, "catacombs-1".to_string()),
        ],
    );
    sleep(20).await;
    assert!(all(&document, ".message.solved").is_empty());
    place_last(&document, last).await;
    assert_eq!(all(&document, ".message.solved").len(), 1);

    click(&document, "button.to-map").await;
    assert_eq!(label(&document, &node("1")), "Board 1, solved");
    assert_eq!(label(&document, &node("2")), "Board 2, open");
    assert_eq!(label(&document, &node("3")), "Board 3, locked");
    // A solved board can be looked at again.
    click(&document, &node("1")).await;
    assert_eq!(all(&document, ".message.solved").len(), 1);
    drop(mounted);
    frame.remove();

    let kept = call(&storage(), "getItem", &[PROGRESS.into()]);
    let kept = kept.as_string().expect("saved progress");
    assert_eq!(
        Progress::from_json(&kept),
        Progress::from_json(&solved(&["catacombs-1"]))
    );
}

#[wasm_bindgen_test]
async fn progress_is_read_back_and_either_branch_opens_the_boss() {
    for branch in [
        ["catacombs-3", "catacombs-5"],
        ["catacombs-4", "catacombs-6"],
    ] {
        let ids = ["catacombs-1", "catacombs-2", branch[0], branch[1]];
        let (frame, document, _mounted) =
            open_with(360, &[(PROGRESS, solved(&ids)), (PLACE, "map".to_string())]);
        sleep(20).await;
        assert_eq!(label(&document, &node("boss")), "The boss, open");
        click(&document, &node("boss")).await;
        assert_eq!(all(&document, ".bone").len(), 17);
        frame.remove();
    }
}

#[wasm_bindgen_test]
async fn a_saved_place_cannot_open_a_locked_board() {
    for place in ["catacombs-boss", "nowhere"] {
        let (frame, document, _mounted) = open_with(360, &[(PLACE, place.to_string())]);
        sleep(20).await;
        assert!(all(&document, ".board").is_empty(), "{place}");
        assert_eq!(all(&document, "button.node").len(), 7, "{place}");
        frame.remove();
    }
}

#[wasm_bindgen_test]
async fn damaged_progress_starts_the_map_again() {
    let (frame, document, _mounted) = open_with(
        360,
        &[
            (PROGRESS, "{\"version\":1,".to_string()),
            (PLACE, "map".to_string()),
        ],
    );
    sleep(20).await;
    assert_eq!(label(&document, &node("1")), "Board 1, open");
    assert_eq!(label(&document, &node("2")), "Board 2, locked");
    frame.remove();
}

#[wasm_bindgen_test]
async fn the_map_fits_without_nodes_overlapping() {
    for width in [360, 1280] {
        let (frame, document, _mounted) = open_with(width, &[(PLACE, "map".to_string())]);
        sleep(20).await;
        let root = get(&document, "documentElement");
        assert!(number(&root, "scrollWidth") <= f64::from(width));
        let boxes: Vec<[f64; 4]> = all(&document, "button.node")
            .iter()
            .map(|node| {
                let rect = rect(node);
                ["left", "top", "right", "bottom"].map(|side| number(&rect, side))
            })
            .collect();
        assert_eq!(boxes.len(), 7);
        for (i, a) in boxes.iter().enumerate() {
            assert!(a[0] >= 0.0 && a[2] <= f64::from(width), "{width}: {a:?}");
            assert!(a[3] - a[1] >= 44.0, "too small to touch");
            for b in &boxes[i + 1..] {
                let apart = a[2] <= b[0] || b[2] <= a[0] || a[3] <= b[1] || b[3] <= a[1];
                assert!(apart, "{width}: {a:?} overlaps {b:?}");
            }
        }
        frame.remove();
    }
}
