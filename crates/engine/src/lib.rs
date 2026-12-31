//! Boneyard game rules. Pure: no clock, network, storage, or global randomness.

/// The engine's version, taken from its package manifest.
pub fn version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}
