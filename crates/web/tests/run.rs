//! The run screens: a short run to a win and to a loss, the seed, and powers.
//!
//! Needs a WebDriver:
//! `CHROMEDRIVER=... cargo test -p web --target wasm32-unknown-unknown`

#![cfg(target_arch = "wasm32")]

use engine::{
    Cell, Direction, GENERATOR_VERSION, Game, Power, Puzzle, Run, SavedRun, power_offer, run_boards,
};
use leptos::wasm_bindgen::{JsCast, JsValue};
use leptos::web_sys::js_sys;
use wasm_bindgen_test::{wasm_bindgen_test, wasm_bindgen_test_configure};
use web::arrow_target;

mod common;
use common::{all, call, get, number, open_run, sleep};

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
    facing: Direction,
}

fn goals(puzzle: &Puzzle) -> Vec<Goal> {
    (puzzle.solution.iter())
        .map(|placement| {
            let [(a, x), (b, y)] = placement.halves();
            let index = (puzzle.dominoes.iter())
                .position(|d| {
                    let pair = (d.first(), d.second());
                    pair == (x, y) || pair == (y, x)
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
            Goal { index, at, facing }
        })
        .collect()
}

fn board(seed: u64, number: usize) -> (Puzzle, Game) {
    let boards = run_boards(seed, GENERATOR_VERSION).expect("a run");
    let built = boards[number].build().expect("a board");
    let game = built.game();
    (built.puzzle, game)
}

/// Solves a run's board in the engine.
fn solve(run: &mut Run, puzzle: &Puzzle) {
    for goal in goals(puzzle) {
        while run.game().facing(goal.index) != Some(goal.facing) {
            run.rotate(goal.index).expect("turns in the tray");
        }
        run.place(goal.index, goal.at).expect("fits");
    }
    assert!(run.game().is_solved());
}

async fn tick() {
    sleep(20).await;
}

fn one(document: &JsValue, selector: &str) -> JsValue {
    let found = all(document, selector);
    assert_eq!(found.len(), 1, "{selector}");
    found[0].clone()
}

async fn click(document: &JsValue, selector: &str) {
    call(&all(document, selector)[0], "click", &[]);
    tick().await;
}

fn text(document: &JsValue, selector: &str) -> String {
    let found = get(&one(document, selector), "textContent");
    found.as_string().expect("text")
}

fn bone(index: usize) -> String {
    format!("button.bone[data-domino='{index}']")
}

fn label(document: &JsValue, index: usize) -> String {
    let bone = one(document, &bone(index));
    call(&bone, "getAttribute", &["aria-label".into()])
        .as_string()
        .expect("a label")
}

/// Sends an event, built by the frame's own constructor, to an element.
async fn send(document: &JsValue, selector: &str, kind: &str, name: &str, init: &[(&str, &str)]) {
    let window = get(document, "defaultView");
    let constructor: js_sys::Function = get(&window, kind).unchecked_into();
    let options = js_sys::Object::new();
    let set = |key: &str, value: JsValue| {
        js_sys::Reflect::set(&options, &key.into(), &value).expect("settable");
    };
    set("bubbles", true.into());
    set("cancelable", true.into());
    for (key, value) in init {
        set(key, (*value).into());
    }
    let args = js_sys::Array::of2(&name.into(), &options);
    let event = js_sys::Reflect::construct(&constructor, &args).expect("an event");
    call(&one(document, selector), "dispatchEvent", &[event]);
    tick().await;
}

async fn key(document: &JsValue, index: usize, key: &str) {
    send(
        document,
        &bone(index),
        "KeyboardEvent",
        "keydown",
        &[("key", key)],
    )
    .await;
}

/// Types or picks a value, as a player would.
async fn enter(document: &JsValue, selector: &str, event: &str, value: &str) {
    let field = one(document, selector);
    js_sys::Reflect::set(&field, &"value".into(), &value.into()).expect("settable");
    send(document, selector, "Event", event, &[]).await;
}

async fn start(document: &JsValue, code: &str) {
    click(document, "button.run-mode").await;
    enter(document, "#run-seed", "input", code).await;
    click(document, "button.play-seed").await;
}

/// The arrow keys that walk a domino from the tray to `goal`.
fn arrows_to(game: &Game, goal: &Goal) -> Vec<&'static str> {
    let mut queue = vec![(game.clone(), Vec::new())];
    let mut seen = vec![None];
    let mut next = 0;
    while let Some((game, path)) = queue.get(next).cloned() {
        next += 1;
        if game.placement(goal.index).map(|p| p.halves()[0].0) == Some(goal.at) {
            return path;
        }
        for (way, name) in ARROWS {
            if let Some(cell) = arrow_target(&game, goal.index, way)
                && !seen.contains(&Some(cell))
            {
                seen.push(Some(cell));
                let mut moved = game.clone();
                moved.place(goal.index, cell).expect("a free position");
                let mut path = path.clone();
                path.push(name);
                queue.push((moved, path));
            }
        }
    }
    panic!("the arrows do not reach {:?}", goal.at);
}

/// Solves the board on screen by keyboard. Only the newest domino ever moves,
/// so it costs no lifts.
async fn solve_by_keyboard(document: &JsValue, puzzle: &Puzzle, mut game: Game) {
    for goal in goals(puzzle) {
        while game.facing(goal.index) != Some(goal.facing) {
            game.rotate(goal.index).expect("turns");
            click(document, &bone(goal.index)).await;
        }
        for name in arrows_to(&game, &goal) {
            key(document, goal.index, name).await;
        }
        game.place(goal.index, goal.at).expect("fits");
    }
}

fn fits_a_phone(document: &JsValue) {
    let root = get(document, "documentElement");
    assert!(number(&root, "scrollWidth") <= 360.0);
}

#[wasm_bindgen_test]
async fn a_short_run_is_won() {
    let (frame, document, _mounted) = open_run(2, &[]);
    click(&document, "button.run-mode").await;
    fits_a_phone(&document);
    start(&document, "2-7").await;
    assert_eq!(text(&document, ".seed"), "Run: board 1 of 2");
    assert_eq!(text(&document, ".seed-code code"), "2-7");
    assert_eq!(text(&document, ".lifts"), "Lifts 10");
    assert!(all(&document, ".undo, .reset").is_empty());
    fits_a_phone(&document);

    let (puzzle, game) = board(7, 0);
    solve_by_keyboard(&document, &puzzle, game).await;
    assert_eq!(all(&document, ".message.solved").len(), 1);
    assert_eq!(all(&document, "button.offer").len(), 3);
    assert_eq!(text(&document, ".lifts"), "Lifts 10");
    fits_a_phone(&document);
    click(&document, "button.offer").await;

    assert_eq!(text(&document, ".seed"), "Run: board 2 of 2");
    assert!(all(&document, "button.offer").is_empty());
    assert!(all(&document, ".board .bone").is_empty());
    let (puzzle, game) = board(7, 1);
    solve_by_keyboard(&document, &puzzle, game).await;
    assert!(text(&document, ".result h2").contains("won"));
    assert!(text(&document, ".result > p:not(.seed-code)").starts_with("Boards solved: 2 of 2."));
    assert!(all(&document, "button.offer").is_empty());
    fits_a_phone(&document);

    click(&document, ".result button.new-run").await;
    assert!(all(&document, ".board").is_empty());
    assert_eq!(all(&document, "#run-seed").len(), 1);
    frame.remove();
}

#[wasm_bindgen_test]
async fn a_short_run_is_lost_when_the_lifts_run_out() {
    let (frame, document, _mounted) = open_run(2, &[]);
    start(&document, "7").await;
    key(&document, 0, "ArrowRight").await;
    assert!(!label(&document, 0).ends_with("locked"));
    key(&document, 1, "ArrowRight").await;
    assert!(label(&document, 0).ends_with(", locked"));
    assert_eq!(all(&document, ".bone.locked").len(), 1);

    // Each turn of the locked domino locks the other.
    for turn in 0..10 {
        click(&document, &bone(turn % 2)).await;
        assert_eq!(text(&document, ".lifts"), format!("Lifts {}", 9 - turn));
    }
    assert!(all(&document, ".result").is_empty());
    let before = label(&document, 0);
    click(&document, &bone(0)).await;
    assert_eq!(text(&document, ".result h2"), "Out of lifts");
    assert!(text(&document, ".result > p:not(.seed-code)").starts_with("Boards solved: 0 of 2."));
    assert_eq!(label(&document, 0), before);

    // Nothing moves any more, and the run button now offers a new one.
    click(&document, &bone(1)).await;
    assert_eq!(label(&document, 0), before);
    click(&document, "button.run-mode").await;
    assert_eq!(all(&document, "#run-seed").len(), 1);
    frame.remove();
}

#[wasm_bindgen_test]
async fn giving_up_takes_two_presses_and_a_run_is_kept() {
    let (frame, document, _mounted) = open_run(2, &[]);
    start(&document, "7").await;
    key(&document, 0, "ArrowRight").await;
    let before = label(&document, 0);

    // Away and back again.
    click(&document, ".levels button").await;
    click(&document, "button.run-mode").await;
    assert_eq!(label(&document, 0), before);

    click(&document, "button.give-up").await;
    assert!(all(&document, ".result").is_empty());
    click(&document, "button.give-up").await;
    assert_eq!(text(&document, ".result h2"), "You gave up");
    frame.remove();
}

#[wasm_bindgen_test]
async fn a_bad_seed_is_refused_and_a_good_one_can_be_copied() {
    let (frame, document, _mounted) = open_run(2, &[]);
    start(&document, "bones").await;
    assert!(text(&document, "[role=alert]").contains("not a run seed"));
    assert!(all(&document, ".board").is_empty());
    start(&document, " 2-12 ").await;
    assert_eq!(text(&document, ".seed-code code"), "2-12");
    click(&document, "button.copy").await;
    // A test page may not be allowed the clipboard. It says either way.
    sleep(200).await;
    assert!(!text(&document, ".copied").is_empty());
    frame.remove();
}

/// A run taken to board `number` with the engine, holding `power` from an
/// earlier board's offer.
fn holding(power: Power, number: u32) -> SavedRun {
    let seed = (0..500)
        .find(|&seed| power_offer(seed, 1).contains(&power))
        .expect("every power is offered");
    let (mut puzzle, game) = board(seed, 0);
    let mut run = Run::new(seed, game);
    for at in 1..number {
        solve(&mut run, &puzzle);
        let offer = run.offer().expect("an offer");
        let take = if at == 1 { power } else { offer[0] };
        run.choose(take).expect("on offer");
        let (next, game) = board(seed, at as usize);
        run.next_board(game).expect("goes on");
        puzzle = next;
    }
    SavedRun {
        run,
        puzzle,
        started: false,
        elapsed_ms: 0,
    }
}

fn kept(saved: &SavedRun) -> [(&'static str, String); 2] {
    [
        ("boneyard.run", saved.to_json()),
        ("boneyard.place", "run".to_string()),
    ]
}

fn tags(document: &JsValue) -> Vec<String> {
    all(document, ".tag")
        .iter()
        .map(|tag| get(tag, "textContent").as_string().expect("text"))
        .collect()
}

#[wasm_bindgen_test]
async fn a_held_power_relaxes_or_reveals_a_rule_on_the_board() {
    // The fifth board is the first in fog.
    for (power, number) in [(Power::Relax, 2), (Power::Reveal, 5)] {
        let saved = holding(power, number);
        let (frame, document, _mounted) = open_run(8, &kept(&saved));
        tick().await;
        let before = tags(&document);
        assert!(all(&document, ".target").is_empty());
        let held = format!("button.power[data-power='{power:?}']");
        click(&document, &held).await;
        assert!(!all(&document, ".target").is_empty());
        fits_a_phone(&document);
        for target in all(&document, ".target") {
            let height = common::number(&common::rect(&target), "height");
            assert!(height >= 44.0, "big enough to tap: {height}");
        }
        click(&document, ".target").await;
        assert!(all(&document, ".target").is_empty());
        assert!(all(&document, &held).is_empty(), "{power:?} was not spent");
        assert_ne!(tags(&document), before);
        frame.remove();
    }
}

#[wasm_bindgen_test]
async fn a_swap_changes_a_domino_and_can_be_taken_back() {
    let saved = holding(Power::SwapValue, 2);
    let old = saved.run.game().dominoes()[1];
    let (frame, document, _mounted) = open_run(8, &kept(&saved));
    tick().await;
    let first = label(&document, 1);
    click(&document, "button.power[data-power='SwapValue']").await;
    enter(&document, ".swap-domino", "change", "1").await;
    let value = (old.first() + 1) % 7;
    enter(&document, ".swap-to", "change", &value.to_string()).await;
    click(&document, "button.do-swap").await;
    assert!(all(&document, ".swap").is_empty());
    assert!(label(&document, 1).starts_with(&format!("Domino {value} and {}", old.second())));
    let pips = all(&document, &format!("{} circle", bone(1)));
    assert_eq!(pips.len(), usize::from(value + old.second()));
    click(&document, "button.swap-back").await;
    assert_eq!(label(&document, 1), first);
    frame.remove();
}

#[wasm_bindgen_test]
async fn unlocking_frees_the_board() {
    let mut saved = holding(Power::Unlock, 2);
    let goals = goals(&saved.puzzle);
    for goal in &goals[..2] {
        while saved.run.game().facing(goal.index) != Some(goal.facing) {
            saved.run.rotate(goal.index).expect("turns");
        }
        saved.run.place(goal.index, goal.at).expect("fits");
    }
    let (frame, document, _mounted) = open_run(8, &kept(&saved));
    tick().await;
    assert_eq!(all(&document, ".bone.locked").len(), 1);
    click(&document, "button.power[data-power='Unlock']").await;
    assert!(all(&document, ".bone.locked").is_empty());
    assert!(all(&document, "button.power[data-power='Unlock']").is_empty());
    frame.remove();
}

#[wasm_bindgen_test]
async fn a_run_left_between_boards_deals_the_next() {
    let (mut puzzle, game) = board(7, 0);
    let mut run = Run::new(7, game);
    solve(&mut run, &puzzle);
    let waiting = SavedRun {
        run: run.clone(),
        puzzle: puzzle.clone(),
        started: true,
        elapsed_ms: 1_000,
    };
    // Still to choose.
    let (frame, document, mounted) = open_run(8, &kept(&waiting));
    tick().await;
    assert_eq!(all(&document, "button.offer").len(), 3);
    drop(mounted);
    frame.remove();

    run.choose(run.offer().expect("an offer")[0])
        .expect("taken");
    puzzle = waiting.puzzle;
    let chosen = SavedRun {
        run,
        puzzle,
        started: true,
        elapsed_ms: 1_000,
    };
    let (frame, document, _mounted) = open_run(8, &kept(&chosen));
    tick().await;
    assert_eq!(text(&document, ".seed"), "Run: board 2 of 8");
    frame.remove();
}
