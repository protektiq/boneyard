//! The Boneyard web app, rendered in the browser.

mod app;
mod clock;
mod draw;
mod play;
mod table;

pub use app::App;
pub use play::arrow_target;

/// The stylesheet Trunk links into the page, for tests that build their own.
pub const STYLE: &str = include_str!("../style.css");
