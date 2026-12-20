//! The third phase: decide which part the player plays and which hand
//! plays each of its notes (see the module docs).

use super::Flags;
use crate::{Hand, PartInfo, WrittenNote};
use std::collections::HashMap;

/// Who plays which part.
pub(super) struct Players {
    /// How many staves each part has.
    staves: Vec<u32>,
    /// Two one-staff parts read as one piano: right hand, then left.
    split_piano: bool,
    /// The part the player plays, unless `split_piano`.
    player: usize,
}

impl Players {
    /// Decide from the parts' names and staves.
    pub fn new(names: &[String], staves: Vec<u32>) -> Players {
        let named = |word: &str| names.iter().position(|n| n.to_lowercase().contains(word));
        // Two one-staff parts are one piano, unless they are named as a
        // duet's.
        let split_piano = names.len() == 2
            && staves.iter().all(|&s| s == 1)
            && named("primo").is_none()
            && named("secondo").is_none();
        let player = named("primo")
            .or_else(|| named("secondo").map(|s| usize::from(s == 0)))
            .unwrap_or(0);
        Players {
            staves,
            split_piano,
            player,
        }
    }

    /// Whether `part` is accompaniment, never expected of the player.
    pub fn accompaniment(&self, part: usize) -> bool {
        !self.split_piano && part != self.player
    }

    /// Whether a part the player plays has more staves than two hands.
    pub fn too_many_staves(&self) -> bool {
        self.staves
            .iter()
            .enumerate()
            .any(|(p, s)| *s > 2 && !self.accompaniment(p))
    }

    /// The hand that plays `n`, written under a `clef` sign.
    pub fn hand(&self, n: &WrittenNote, clef: Option<&str>) -> Hand {
        if self.split_piano {
            if n.part == 0 {
                Hand::Right
            } else {
                Hand::Left
            }
        } else if self.staves[n.part] > 1 {
            if n.staff == 1 {
                Hand::Right
            } else {
                Hand::Left
            }
        } else if clef == Some("F") {
            Hand::Left
        } else {
            Hand::Right
        }
    }

    /// The parts, named `names`.
    pub fn parts(&self, names: Vec<String>) -> Vec<PartInfo> {
        names
            .into_iter()
            .zip(&self.staves)
            .enumerate()
            .map(|(p, (name, &staves))| PartInfo {
                name,
                staves,
                accompaniment: self.accompaniment(p),
            })
            .collect()
    }
}

/// Flag measures where one hand has two voices sounding at once.
pub(super) fn check_voices(notes: &[WrittenNote], flags: &mut Flags) {
    let mut by: HashMap<(usize, Hand), Vec<&WrittenNote>> = HashMap::new();
    for n in notes
        .iter()
        .filter(|n| n.pitch.is_some() && !n.accompaniment)
    {
        by.entry((n.measure, n.hand)).or_default().push(n);
    }
    let mut keys: Vec<_> = by.keys().copied().collect();
    keys.sort();
    for key in keys {
        let ns = &by[&key];
        let overlap = ns.iter().any(|a| {
            ns.iter().any(|b| {
                a.voice != b.voice
                    && a.offset < b.offset + b.duration
                    && b.offset < a.offset + a.duration
            })
        });
        if overlap {
            flags.add(Some(key.0), "two voices in one hand");
        }
    }
}
