//! Where a run begins, and the seed that names it: copied from one run and
//! pasted to play the same boards again.

use engine::{GENERATOR_VERSION, RUN_BOARDS, STARTING_LIFTS, run_boards};
use leptos::ev::SubmitEvent;
use leptos::prelude::*;
use leptos::wasm_bindgen::closure::Closure;
use leptos::wasm_bindgen::{JsCast, JsValue};
use leptos::web_sys::js_sys::{Function, Reflect, global};

use crate::app::random_seed;

/// What names a run: the generator version and the seed, such as `2-1234`.
/// Without the version, an old seed would deal other boards after an update.
pub fn code(version: u32, seed: u64) -> String {
    format!("{version}-{seed}")
}

/// Reads a pasted code. A bare number is a seed for the current version.
fn parse(text: &str) -> Option<(u32, u64)> {
    let text = text.trim();
    let (version, seed) = match text.split_once('-') {
        Some((version, seed)) => (version.parse().ok()?, seed),
        None => (GENERATOR_VERSION, text),
    };
    let seed = seed.parse().ok()?;
    // The engine knows which versions can make a run.
    run_boards(seed, version).ok()?;
    Some((version, seed))
}

/// Puts text on the clipboard, and says whether it got there.
fn copy(text: &str, said: RwSignal<&'static str>) {
    const FAILED: &str = "Not copied. Select the seed instead.";
    let write = || -> Option<()> {
        let navigator = Reflect::get(&global(), &"navigator".into()).ok()?;
        let clipboard = Reflect::get(&navigator, &"clipboard".into()).ok()?;
        let write = Reflect::get(&clipboard, &"writeText".into()).ok()?;
        let write = write.dyn_into::<Function>().ok()?;
        let promise = write.call1(&clipboard, &text.into()).ok()?;
        let then = Reflect::get(&promise, &"then".into()).ok()?;
        let then = then.dyn_into::<Function>().ok()?;
        let done = Closure::once_into_js(move |_: JsValue| {
            said.try_set("Copied");
        });
        let refused = Closure::once_into_js(move |_: JsValue| {
            said.try_set(FAILED);
        });
        then.call2(&promise, &done, &refused).ok()?;
        Some(())
    };
    if write().is_none() {
        said.set(FAILED);
    }
}

/// A run's code with a button that copies it.
#[component]
pub fn SeedCode(version: u32, seed: u64) -> impl IntoView {
    let said = RwSignal::new("");
    let code = code(version, seed);
    let shown = code.clone();
    view! {
        <p class="seed-code">
            <span class="readout">"Run seed " <code>{shown}</code></span>
            <button type="button" class="copy" on:click=move |_| copy(&code, said)>
                "Copy"
            </button>
            <span class="copied" role="status">{move || said.get()}</span>
        </p>
    }
}

#[component]
pub fn RunStart(
    /// Asked for a run by its generator version and seed.
    on_start: Callback<(u32, u64)>,
    /// How many boards a run has.
    length: u32,
) -> impl IntoView {
    let text = RwSignal::new(String::new());
    let refused = RwSignal::new(false);
    let pasted = move |event: SubmitEvent| {
        event.prevent_default();
        let read = parse(&text.get_untracked());
        refused.set(read.is_none());
        if let Some(run) = read {
            on_start.run(run);
        }
    };
    let boss = if length == RUN_BOARDS {
        ", the last a boss"
    } else {
        ""
    };
    view! {
        <section class="panel run-start" aria-label="Start a run">
            <h2>"A run"</h2>
            <p>
                {format!("{length} boards, each harder than the one before{boss}. ")}
                "A domino locks when you place the next, and changing a locked one costs a lift. "
                {format!("You have {STARTING_LIFTS} lifts for the whole run, and no undo. ")}
                "After each board you take a power."
            </p>
            <button
                type="button"
                class="new-run"
                on:click=move |_| on_start.run((GENERATOR_VERSION, random_seed()))
            >
                "Start a new run"
            </button>
            <form on:submit=pasted novalidate>
                <label for="run-seed">"Or paste a run seed"</label>
                <input
                    id="run-seed"
                    type="text"
                    autocomplete="off"
                    spellcheck="false"
                    prop:value=move || text.get()
                    on:input=move |event| text.set(event_target_value(&event))
                />
                <button type="submit" class="play-seed">"Play this seed"</button>
            </form>
            {move || {
                refused
                    .get()
                    .then(|| view! { <p role="alert">"That is not a run seed."</p> })
            }}
        </section>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_code_reads_back() {
        let code = code(GENERATOR_VERSION, u64::MAX);
        assert_eq!(parse(&code), Some((GENERATOR_VERSION, u64::MAX)));
        assert_eq!(parse("  17\n"), Some((GENERATOR_VERSION, 17)));
    }

    #[test]
    fn what_is_not_a_code_is_refused() {
        for bad in ["", "-", "x", "2-", "1-5", "99-5", "2-5-5", "2- 5", "-5"] {
            assert_eq!(parse(bad), None, "{bad}");
        }
    }
}
