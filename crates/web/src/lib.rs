//! The Boneyard web app, rendered in the browser.

mod app;
mod draw;

pub use app::App;

/// The stylesheet Trunk links into the page, for tests that build their own.
pub const STYLE: &str = include_str!("../style.css");
