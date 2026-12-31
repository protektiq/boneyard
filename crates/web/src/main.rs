use engine::Difficulty;
use leptos::prelude::*;
use leptos::web_sys::js_sys::Math;
use web::App;

fn main() {
    let seed = random_seed();
    leptos::mount::mount_to_body(move || view! { <App seed difficulty=Difficulty::Easy/> });
}

/// The engine takes no randomness of its own, so the page supplies the seed.
fn random_seed() -> u64 {
    u64::from((Math::random() * f64::from(u32::MAX)) as u32)
}
