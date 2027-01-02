//! The Boneyard web app, rendered in the browser.

mod app;
mod clock;
mod deal;
mod draw;
mod focus;
mod hint;
mod lobby;
mod map;
mod net;
mod play;
mod run_start;
mod store;
mod story;
mod sync;
mod table;

pub use app::{App, random_seed};
pub use deal::serve;
pub use net::{linked_ghost, linked_room};
pub use play::arrow_target;

/// The stylesheet Trunk links into the page, for tests that build their own.
pub const STYLE: &str = include_str!("../style.css");
