use engine::Difficulty;
use leptos::prelude::*;
use web::{App, random_seed};

fn main() {
    let seed = random_seed();
    // Trunk names the worker's script after its binary.
    let worker = "worker_loader.js";
    leptos::mount::mount_to_body(move || {
        view! { <App seed difficulty=Difficulty::Easy worker/> }
    });
}
