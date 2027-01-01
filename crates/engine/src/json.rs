//! Boards as JSON, tagged with a format version.

use std::fmt;

use serde::{Deserialize, Serialize};

use crate::{Board, BoardError, Region};

/// The version written into every saved board.
pub const FORMAT_VERSION: u32 = 1;

/// Read first, so a newer format is reported by its number.
#[derive(Deserialize)]
struct Header {
    version: u32,
}

#[derive(Serialize)]
struct Saved<'a> {
    version: u32,
    regions: &'a [Region],
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Loaded {
    #[serde(rename = "version")]
    _version: u32,
    regions: Vec<Region>,
}

impl Board {
    pub fn to_json(&self) -> String {
        let saved = Saved {
            version: FORMAT_VERSION,
            regions: self.regions(),
        };
        serde_json::to_string(&saved).expect("a board holds only numbers, lists, and names")
    }

    pub fn from_json(text: &str) -> Result<Board, JsonError> {
        // A JSON array would otherwise be read as the fields in order.
        if !text.trim_start().starts_with('{') {
            return Err(JsonError::Syntax("a board must be a JSON object".into()));
        }
        let syntax = |error: serde_json::Error| JsonError::Syntax(error.to_string());
        let header: Header = serde_json::from_str(text).map_err(syntax)?;
        if header.version != FORMAT_VERSION {
            return Err(JsonError::Version(header.version));
        }
        let loaded: Loaded = serde_json::from_str(text).map_err(syntax)?;
        Board::new(loaded.regions).map_err(JsonError::Board)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum JsonError {
    /// The JSON reads, but a saved game could not have been in that state.
    Damaged(&'static str),
    /// The text is not JSON in the expected shape.
    Syntax(String),
    /// The board was written in a format this engine does not read.
    Version(u32),
    /// The JSON reads, but does not describe a legal board.
    Board(BoardError),
}

impl fmt::Display for JsonError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            JsonError::Damaged(what) => write!(f, "damaged save: {what}"),
            JsonError::Syntax(message) => write!(f, "unreadable JSON: {message}"),
            JsonError::Version(version) => write!(f, "unknown format version {version}"),
            JsonError::Board(error) => write!(f, "invalid board: {error}"),
        }
    }
}

impl std::error::Error for JsonError {}
