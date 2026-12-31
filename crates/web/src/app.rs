//! The page: a board, its tray, and a choice of size.

use engine::{Difficulty, GENERATOR_VERSION, generate};
use leptos::prelude::*;
use leptos::web_sys::js_sys::Math;

use crate::table::PlayTable;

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
                    Ok(puzzle) => view! { <PlayTable puzzle/> }.into_any(),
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
