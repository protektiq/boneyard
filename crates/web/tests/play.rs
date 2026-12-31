//! Plays whole boards through the page, by pointer and by keyboard.
//!
//! The pointer and key events are made by the test. A synthetic key press has
//! no default action, so `press` clicks the focused button on Enter, as a
//! browser does, and `tab` walks the buttons in page order.
//!
//! Needs a WebDriver:
//! `CHROMEDRIVER=... cargo test -p web --target wasm32-unknown-unknown`

#![cfg(target_arch = "wasm32")]

use std::collections::{BTreeMap, VecDeque};

use engine::{
    Cell, Difficulty, Direction, GENERATOR_VERSION, Game, Placement, Puzzle, RegionStatus, generate,
};
use leptos::wasm_bindgen::{JsCast, JsValue};
use leptos::web_sys::js_sys;
use wasm_bindgen_test::{wasm_bindgen_test, wasm_bindgen_test_configure};
use web::arrow_target;

mod common;
use common::{all, call, get, number, open, rect};

wasm_bindgen_test_configure!(run_in_browser);

const ARROWS: [(Direction, &str); 4] = [
    (Direction::Right, "ArrowRight"),
    (Direction::Down, "ArrowDown"),
    (Direction::Left, "ArrowLeft"),
    (Direction::Up, "ArrowUp"),
];

/// Where one domino goes in the generator's solution.
struct Goal {
    index: usize,
    at: Cell,
    other: Cell,
    facing: Direction,
}

fn goals(puzzle: &Puzzle) -> Vec<Goal> {
    puzzle
        .solution
        .iter()
        .map(|placement| {
            let [(a, x), (b, y)] = placement.halves();
            let index = puzzle
                .dominoes
                .iter()
                .position(|d| {
                    (d.first(), d.second()) == (x, y) || (d.first(), d.second()) == (y, x)
                })
                .expect("in the tray");
            let (at, other) = if puzzle.dominoes[index].first() == x {
                (a, b)
            } else {
                (b, a)
            };
            let facing = if other.row == at.row {
                if other.col > at.col {
                    Direction::Right
                } else {
                    Direction::Left
                }
            } else if other.row > at.row {
                Direction::Down
            } else {
                Direction::Up
            };
            Goal {
                index,
                at,
                other,
                facing,
            }
        })
        .collect()
}

fn turns(facing: Direction) -> usize {
    ARROWS
        .iter()
        .position(|&(direction, _)| direction == facing)
        .expect("a direction")
}

async fn tick() {
    leptos::task::tick().await;
    leptos::task::tick().await;
}

fn attribute(element: &JsValue, name: &str) -> Option<String> {
    call(element, "getAttribute", &[name.into()]).as_string()
}

fn one(document: &JsValue, selector: &str) -> JsValue {
    let found = all(document, selector);
    assert_eq!(found.len(), 1, "{selector}");
    found[0].clone()
}

fn bone(document: &JsValue, index: usize) -> JsValue {
    one(document, &format!("button.bone[data-domino='{index}']"))
}

fn cell(document: &JsValue, cell: Cell) -> JsValue {
    one(
        document,
        &format!(".cell[data-row='{}'][data-col='{}']", cell.row, cell.col),
    )
}

fn centre(element: &JsValue) -> (f64, f64) {
    let rect = rect(element);
    (
        number(&rect, "left") + number(&rect, "width") / 2.0,
        number(&rect, "top") + number(&rect, "height") / 2.0,
    )
}

/// Sends an event, built by the frame's own constructor, to an element.
fn dispatch(
    document: &JsValue,
    target: &JsValue,
    kind: &str,
    name: &str,
    init: &[(&str, JsValue)],
) -> bool {
    let window = get(document, "defaultView");
    let constructor: js_sys::Function = get(&window, kind).unchecked_into();
    let options = js_sys::Object::new();
    for (key, value) in [("bubbles", true.into()), ("cancelable", true.into())]
        .iter()
        .chain(init)
    {
        js_sys::Reflect::set(&options, &(*key).into(), value).expect("settable");
    }
    let args = js_sys::Array::of2(&name.into(), &options);
    let event = js_sys::Reflect::construct(&constructor, &args).expect("an event");
    call(target, "dispatchEvent", &[event])
        .as_bool()
        .expect("a bool")
}

fn pointer(document: &JsValue, target: &JsValue, name: &str, (x, y): (f64, f64)) {
    let init = [
        ("pointerId", 1.into()),
        ("button", 0.into()),
        ("isPrimary", true.into()),
        ("clientX", x.into()),
        ("clientY", y.into()),
    ];
    dispatch(document, target, "PointerEvent", name, &init);
}

async fn click(document: &JsValue, index: usize) {
    let element = bone(document, index);
    let at = centre(&element);
    pointer(document, &element, "pointerdown", at);
    pointer(document, &element, "pointerup", at);
    tick().await;
}

/// Picks a domino up by its middle and moves it to `to`, without letting go.
async fn carry(document: &JsValue, index: usize, to: (f64, f64)) -> JsValue {
    let element = bone(document, index);
    let from = centre(&element);
    let hit = call(
        document,
        "elementFromPoint",
        &[from.0.into(), from.1.into()],
    );
    assert_eq!(hit, element, "domino {index} is covered");
    pointer(document, &element, "pointerdown", from);
    pointer(document, &element, "pointermove", to);
    tick().await;
    element
}

async fn drag(document: &JsValue, index: usize, to: (f64, f64)) {
    let element = carry(document, index, to).await;
    pointer(document, &element, "pointerup", to);
    tick().await;
}

fn between(document: &JsValue, a: Cell, b: Cell) -> (f64, f64) {
    let (a, b) = (centre(&cell(document, a)), centre(&cell(document, b)));
    ((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0)
}

fn landing(document: &JsValue) -> Vec<(String, String)> {
    let mut cells: Vec<(String, String)> = all(document, ".cell.landing")
        .iter()
        .map(|cell| {
            (
                attribute(cell, "data-row").expect("row"),
                attribute(cell, "data-col").expect("col"),
            )
        })
        .collect();
    cells.sort();
    cells
}

/// Where the page says a domino's first half is, and which way it faces.
fn shown(document: &JsValue, index: usize) -> (Option<Cell>, Direction) {
    let element = bone(document, index);
    let number = |name| attribute(&element, name).map(|text| text.parse().expect("a number"));
    let at = number("data-row")
        .zip(number("data-col"))
        .map(|(row, col)| Cell { row, col });
    let facing = match attribute(&element, "data-facing").as_deref() {
        Some("right") => Direction::Right,
        Some("down") => Direction::Down,
        Some("left") => Direction::Left,
        Some("up") => Direction::Up,
        other => panic!("facing {other:?}"),
    };
    (at, facing)
}

/// Reads the page and asks the engine whether every region is met.
fn assert_solved(document: &JsValue, puzzle: &Puzzle) {
    let mut placements = Vec::new();
    for (index, &domino) in puzzle.dominoes.iter().enumerate() {
        let (at, facing) = shown(document, index);
        let first = at.unwrap_or_else(|| panic!("domino {index} is still in the tray"));
        let mut second = first;
        match facing {
            Direction::Right => second.col += 1,
            Direction::Down => second.row += 1,
            Direction::Left => second.col -= 1,
            Direction::Up => second.row -= 1,
        }
        placements.push(Placement::new(domino, first, second).expect("adjacent"));

        // The domino is drawn over the two cells it says it covers.
        let drawn = centre(&bone(document, index));
        let expected = between(document, first, second);
        assert!((drawn.0 - expected.0).abs() < 1.0 && (drawn.1 - expected.1).abs() < 1.0);
    }
    let statuses = puzzle.board.check(&placements).expect("legal placements");
    assert!(statuses.iter().all(|&status| status == RegionStatus::Met));

    // Rule tags sit over the dominoes, but never over a pip.
    for tag in all(document, ".tag") {
        let tag = rect(&tag);
        for pip in all(document, ".board .domino circle") {
            let pip = rect(&pip);
            let apart = number(&tag, "right") <= number(&pip, "left")
                || number(&tag, "left") >= number(&pip, "right")
                || number(&tag, "bottom") <= number(&pip, "top")
                || number(&tag, "top") >= number(&pip, "bottom");
            let edges =
                |r: &JsValue| ["left", "top", "right", "bottom"].map(|side| number(r, side));
            assert!(apart, "tag {:?} covers pip {:?}", edges(&tag), edges(&pip));
        }
    }
}

fn puzzle(difficulty: Difficulty, seed: u64) -> Puzzle {
    generate(seed, difficulty, GENERATOR_VERSION).expect("a board")
}

async fn solve_by_dragging(width: u32, difficulty: Difficulty, seed: u64) {
    let puzzle = puzzle(difficulty, seed);
    let (frame, inner, mounted) = open(width, difficulty, seed);
    for goal in goals(&puzzle) {
        for _ in 0..turns(goal.facing) {
            click(&inner, goal.index).await;
        }
        assert_eq!(shown(&inner, goal.index), (None, goal.facing));

        let to = between(&inner, goal.at, goal.other);
        let element = carry(&inner, goal.index, to).await;
        let mut expected: Vec<(String, String)> = [goal.at, goal.other]
            .map(|c| (c.row.to_string(), c.col.to_string()))
            .to_vec();
        expected.sort();
        assert_eq!(landing(&inner), expected);
        pointer(&inner, &element, "pointerup", to);
        tick().await;

        assert!(landing(&inner).is_empty());
        assert_eq!(shown(&inner, goal.index), (Some(goal.at), goal.facing));
    }
    assert_solved(&inner, &puzzle);
    drop(mounted);
    frame.remove();
}

#[wasm_bindgen_test]
async fn a_board_can_be_solved_by_dragging() {
    for difficulty in [Difficulty::Easy, Difficulty::Medium, Difficulty::Hard] {
        solve_by_dragging(360, difficulty, 1).await;
    }
    solve_by_dragging(1280, Difficulty::Hard, 2).await;
}

#[wasm_bindgen_test]
async fn a_bad_drop_returns_and_a_drop_off_the_board_goes_to_the_tray() {
    let puzzle = puzzle(Difficulty::Easy, 1);
    let (frame, inner, mounted) = open(360, Difficulty::Easy, 1);
    let goals = goals(&puzzle);
    let (first, second) = (&goals[0], &goals[1]);
    for goal in [first, second] {
        for _ in 0..turns(goal.facing) {
            click(&inner, goal.index).await;
        }
    }
    let to = between(&inner, first.at, first.other);
    drag(&inner, first.index, to).await;

    // Onto a domino already there, far enough from any free position.
    let taken = between(&inner, first.at, first.other);
    let element = carry(&inner, second.index, taken).await;
    let lit = landing(&inner);
    pointer(&inner, &element, "pointercancel", taken);
    tick().await;
    assert_eq!(shown(&inner, second.index).0, None, "{lit:?}");

    // A cancelled drag changes nothing, and neither does dropping in place.
    let element = carry(&inner, first.index, (2.0, 2.0)).await;
    pointer(&inner, &element, "pointercancel", (2.0, 2.0));
    tick().await;
    assert_eq!(shown(&inner, first.index).0, Some(first.at));
    let element = carry(&inner, first.index, (2.0, 2.0)).await;
    pointer(&inner, &element, "pointermove", to);
    pointer(&inner, &element, "pointerup", to);
    tick().await;
    assert_eq!(shown(&inner, first.index), (Some(first.at), first.facing));
    assert!(all(&inner, ".ghost").is_empty());

    // Off the board.
    drag(&inner, first.index, (2.0, 2.0)).await;
    assert_eq!(shown(&inner, first.index), (None, first.facing));
    drop(mounted);
    frame.remove();
}

/// Presses a key on whatever has focus.
async fn press(document: &JsValue, key: &str) {
    let focused = get(document, "activeElement");
    let taken = !dispatch(
        document,
        &focused,
        "KeyboardEvent",
        "keydown",
        &[("key", key.into())],
    );
    if key == "Enter" && !taken {
        call(&focused, "click", &[]);
    }
    tick().await;
}

/// Moves focus on until it reaches that domino.
fn tab(document: &JsValue, index: usize) {
    let buttons = all(document, "button");
    let wanted = bone(document, index);
    for _ in 0..=buttons.len() {
        let focused = get(document, "activeElement");
        if focused == wanted {
            return;
        }
        let next = buttons
            .iter()
            .position(|button| *button == focused)
            .map_or(0, |at| (at + 1) % buttons.len());
        assert_eq!(number(&buttons[next], "tabIndex"), 0.0);
        call(&buttons[next], "focus", &[]);
    }
    panic!("Tab never reaches domino {index}");
}

/// The shortest run of arrow keys that takes a domino to `goal`.
fn route(game: &Game, index: usize, goal: Cell) -> Vec<&'static str> {
    let at = |game: &Game| game.placement(index).map(|p| p.halves()[0].0);
    let mut seen = BTreeMap::new();
    let mut queue = VecDeque::from([(game.clone(), Vec::new())]);
    while let Some((game, keys)) = queue.pop_front() {
        if at(&game) == Some(goal) {
            return keys;
        }
        for (direction, key) in ARROWS {
            if let Some(cell) = arrow_target(&game, index, direction)
                && seen.insert(cell, ()).is_none()
            {
                let mut next = game.clone();
                next.place(index, cell).expect("a free position");
                let mut keys = keys.clone();
                keys.push(key);
                queue.push_back((next, keys));
            }
        }
    }
    panic!("the arrow keys never reach {goal:?}");
}

#[wasm_bindgen_test]
async fn a_board_can_be_solved_by_keyboard_alone() {
    for (difficulty, seed) in [(Difficulty::Easy, 2), (Difficulty::Hard, 1)] {
        let puzzle = puzzle(difficulty, seed);
        let (frame, inner, mounted) = open(360, difficulty, seed);
        let mut game = Game::new(puzzle.board.clone(), puzzle.dominoes.clone());
        for goal in goals(&puzzle) {
            tab(&inner, goal.index);
            for _ in 0..turns(goal.facing) {
                press(&inner, "Enter").await;
                game.rotate(goal.index).expect("turns");
            }
            for key in route(&game, goal.index, goal.at) {
                press(&inner, key).await;
                // Focus stays with the domino as it leaves the tray.
                assert_eq!(get(&inner, "activeElement"), bone(&inner, goal.index));
            }
            game.place(goal.index, goal.at).expect("fits");
            assert_eq!(shown(&inner, goal.index), (Some(goal.at), goal.facing));
        }
        assert_solved(&inner, &puzzle);

        // Delete sends the focused domino back, and Enter turns it on the board.
        let index = goals(&puzzle)[0].index;
        tab(&inner, index);
        let before = shown(&inner, index);
        press(&inner, "Enter").await;
        game.rotate(index).expect("turns");
        let after = game.placement(index).map(|p| p.halves()[0].0);
        assert_eq!(
            shown(&inner, index),
            (after, game.facing(index).expect("facing"))
        );
        assert_ne!(shown(&inner, index), before);
        press(&inner, "Delete").await;
        assert_eq!(shown(&inner, index).0, None);
        assert_eq!(get(&inner, "activeElement"), bone(&inner, index));

        drop(mounted);
        frame.remove();
    }
}
