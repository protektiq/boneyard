//! The page: a board, its tray, and a choice of size.

use engine::{Difficulty, Domino, GENERATOR_VERSION, Game, Puzzle, generate};
use leptos::prelude::*;
use leptos::web_sys::js_sys::Math;

use crate::draw;

/// The engine takes no randomness of its own, so the page supplies each seed.
pub fn random_seed() -> u64 {
    u64::from((Math::random() * f64::from(u32::MAX)) as u32)
}

#[component]
pub fn App(seed: u64, difficulty: Difficulty) -> impl IntoView {
    let choice = RwSignal::new((seed, difficulty));
    let levels = [
        (Difficulty::Easy, "Easy"),
        (Difficulty::Medium, "Medium"),
        (Difficulty::Hard, "Hard"),
    ];

    view! {
        <main>
            <header>
                <div>
                    <h1>"Boneyard"</h1>
                    <p class="lede">"Every bone has a place."</p>
                </div>
                <Ornament/>
            </header>
            <div class="bar">
                <div class="levels" role="group" aria-label="New board">
                    {levels
                        .map(|(level, name)| {
                            view! {
                                <button
                                    type="button"
                                    aria-pressed=move || (choice.get().1 == level).to_string()
                                    on:click=move |_| choice.set((random_seed(), level))
                                >
                                    {name}
                                </button>
                            }
                        })}
                </div>
                <p class="readout">"seed " {move || choice.get().0}</p>
            </div>
            {move || {
                let (seed, difficulty) = choice.get();
                match generate(seed, difficulty, GENERATOR_VERSION) {
                    Ok(puzzle) => view! { <Table puzzle/> }.into_any(),
                    Err(error) => view! { <p role="alert">{error.to_string()}</p> }.into_any(),
                }
            }}
            <dl class="key">
                <div><dt>"7"</dt><dd>"Adds up to 7"</dd></div>
                <div><dt>">7"</dt><dd>"More than 7"</dd></div>
                <div><dt>"<7"</dt><dd>"Less than 7"</dd></div>
                <div><dt>"="</dt><dd>"Every half matches"</dd></div>
                <div><dt>"≠"</dt><dd>"Every half differs"</dd></div>
            </dl>
            <footer class="readout">"engine " {engine::version()}</footer>
        </main>
    }
}

/// The board on its sheet of paper, with the tray beside or below it.
#[component]
fn Table(puzzle: Puzzle) -> impl IntoView {
    let game = Game::new(puzzle.board, puzzle.dominoes);
    let board = game.board();
    let cells = || board.regions().iter().flat_map(|region| &region.cells);
    let rows = cells()
        .map(|cell| u16::from(cell.row) + 1)
        .max()
        .unwrap_or(0);
    let cols = cells()
        .map(|cell| u16::from(cell.col) + 1)
        .max()
        .unwrap_or(0);
    let tones = draw::tones(board);

    let squares = board
        .regions()
        .iter()
        .zip(&tones)
        .flat_map(|(region, tone)| {
            let class = match tone {
                Some(tone) => format!("cell tone-{tone}"),
                None => "cell".to_string(),
            };
            region.cells.iter().map(move |cell| {
                view! {
                    <rect
                        class=class.clone()
                        x=u32::from(cell.col) * 100
                        y=u32::from(cell.row) * 100
                        width="100"
                        height="100"
                    />
                }
            })
        })
        .collect_view();
    let outlines = board
        .regions()
        .iter()
        .flat_map(draw::outline)
        .map(|line| {
            let [x1, y1, x2, y2] = line.map(|at| u32::from(at) * 100);
            view! { <line x1=x1 y1=y1 x2=x2 y2=y2/> }
        })
        .collect_view();
    // A tag hangs on the bottom right corner of its region's last cell.
    let tags = board
        .regions()
        .iter()
        .zip(&tones)
        .filter_map(|(region, tone)| {
            let class = match tone {
                Some(tone) => format!("tag tone-{tone}"),
                None => "tag".to_string(),
            };
            let rule = region.rule?;
            let last = region.cells.iter().max()?;
            let at = format!(
                "--x:{};--y:{}",
                u16::from(last.col) + 1,
                u16::from(last.row) + 1
            );
            Some(view! {
                <span class=class style=at role="img" aria-label=draw::tag_label(rule, region)>
                    {draw::tag_text(rule)}
                </span>
            })
        })
        .collect_view();
    let tray = game
        .dominoes()
        .iter()
        .map(|&domino| view! { <li><Bone domino/></li> })
        .collect_view();

    view! {
        <div class="table">
            <section class="sheet" aria-label="Board">
                <div class="board" style=format!("--cols:{cols};--rows:{rows}")>
                    <svg viewBox=format!("0 0 {} {}", cols * 100, rows * 100) aria-hidden="true">
                        {squares}
                        <g class="outline">{outlines}</g>
                    </svg>
                    {tags}
                </div>
            </section>
            <section class="tray" aria-label="Tray">
                <h2>"The tray"</h2>
                <ul>{tray}</ul>
            </section>
        </div>
    }
}

/// One domino, lying flat with its first half on the left.
#[component]
fn Bone(domino: Domino) -> impl IntoView {
    let halves = [(domino.first(), 0), (domino.second(), 100)];
    let pips = halves
        .into_iter()
        .flat_map(|(value, left)| {
            draw::pips(value).iter().map(move |&spot| {
                let x = left + 25 + u32::from(spot % 3) * 25;
                let y = 25 + u32::from(spot / 3) * 25;
                view! { <circle cx=x cy=y r="9"/> }
            })
        })
        .collect_view();
    let label = format!("Domino {} and {}", domino.first(), domino.second());

    view! {
        <svg class="domino" viewBox="0 0 200 100" role="img" aria-label=label>
            <rect x="2" y="2" width="196" height="96" rx="12"/>
            <line x1="100" y1="12" x2="100" y2="88"/>
            {pips}
        </svg>
    }
}

/// A moon with an eye in it, floating over a doorway.
#[component]
fn Ornament() -> impl IntoView {
    view! {
        <svg class="ornament" viewBox="0 0 160 90" aria-hidden="true">
            <path class="door" d="M98 88V42a22 22 0 0 1 44 0v46"/>
            <circle class="moon" cx="52" cy="40" r="32"/>
            <path class="lid" d="M32 40q20-19 40 0q-20 19-40 0z"/>
            <circle class="iris" cx="52" cy="40" r="7"/>
            <path class="guide" d="M4 88h152M52 76v12M120 4v12"/>
        </svg>
    }
}
