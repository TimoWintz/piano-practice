//! What the desktop window asks for and gets back: the library of pieces,
//! a take's summary and result, the player's review of it, and the
//! profiles. The Tauri commands are a thin layer over these, so they can be
//! tested without a window, and their TypeScript types are generated from
//! these (see `apps/desktop/bindings`).

mod library;
mod takes;

pub use library::*;
pub use takes::*;

use crate::profiles::Profile;
use serde::Serialize;
use ts_rs::TS;

/// The pieces of a library a query finds, in order: indices into the
/// pieces of the library with this version.
#[derive(Clone, Debug, Serialize, TS)]
pub struct Arrangement {
    pub version: u64,
    pub order: Vec<usize>,
}

impl Arrangement {
    pub fn of(library: &Library, query: &crate::catalogue::Query) -> Arrangement {
        Arrangement {
            version: library.version,
            order: query.arrange(&library.pieces),
        }
    }
}

/// The MIDI ports and microphones the window offers.
#[derive(Clone, Debug, Serialize, TS)]
pub struct Ports {
    pub inputs: Vec<String>,
    pub outputs: Vec<String>,
    pub microphones: Vec<String>,
}

#[derive(Clone, Debug, Serialize, TS)]
pub struct Profiles {
    /// The open profile's id, or `None` when `$PIANO_DB` names the log.
    pub current: Option<String>,
    /// Every profile; only the open log with `$PIANO_DB`.
    pub profiles: Vec<Profile>,
}
