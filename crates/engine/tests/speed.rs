//! How long a Hard board takes to make in WebAssembly. There is no clock to
//! read there, so CI puts a time limit on the whole run: 100 boards in 200
//! seconds is the 2 seconds a board that the build plan asks for.
//!
//! ```sh
//! cargo test --release -p engine --target wasm32-unknown-unknown --test speed
//! ```
#![cfg(target_arch = "wasm32")]

use engine::{Difficulty, GENERATOR_VERSION, generate};
use wasm_bindgen_test::wasm_bindgen_test;

#[wasm_bindgen_test]
fn a_hundred_hard_boards() {
    for seed in 0..100 {
        generate(seed, Difficulty::Hard, GENERATOR_VERSION).unwrap();
    }
}
