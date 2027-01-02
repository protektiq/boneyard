use engine::Difficulty;
use leptos::prelude::*;
use web::{App, linked_room, random_seed};

fn main() {
    let seed = random_seed();
    // Trunk names the worker's script after its binary.
    let worker = "worker_loader.js";
    let room = linked_room();
    leptos::mount::mount_to_body(move || {
        view! { <App seed difficulty=Difficulty::Easy worker room/> }
    });
}
