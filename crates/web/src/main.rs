use engine::Difficulty;
use leptos::prelude::*;
use leptos::web_sys::js_sys::{Reflect, global};
use web::{App, random_seed};

fn main() {
    let seed = random_seed();
    // Trunk names the worker's script after its binary.
    let worker = "worker_loader.js";
    // Fog has no button yet: the Catacombs map will deal it. Until then,
    // adding `?fog` to the address deals fog boards.
    let fog = location_search().is_some_and(|search| search == "?fog");
    leptos::mount::mount_to_body(move || {
        view! { <App seed difficulty=Difficulty::Easy worker fog/> }
    });
}

/// The part of the address from the `?` on. Read by name, so that `web-sys`
/// need not be a direct dependency.
fn location_search() -> Option<String> {
    let location = Reflect::get(&global(), &"location".into()).ok()?;
    Reflect::get(&location, &"search".into()).ok()?.as_string()
}
