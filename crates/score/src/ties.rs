//! Following tie chains, shared by the parser (which links each continuation
//! to its head) and by segments (which merge a chain into one expected note).

use crate::{WrittenNote, Q};
use std::collections::HashMap;

/// The open tie chains while notes are visited in time order. `H` is what
/// the caller knows a chain's head by.
pub(crate) struct TieChains<H> {
    /// (part, staff, pitch) -> (head, where the chain so far ends)
    open: HashMap<(usize, u32, u8), (H, Q)>,
}

impl<H: Copy> TieChains<H> {
    pub fn new() -> Self {
        TieChains {
            open: HashMap::new(),
        }
    }

    /// The head of the open chain that `n`, struck at `onset`, continues, if
    /// any and if `can_link` accepts it: `n` is then no new attack, and the
    /// chain runs on through it, or ends with it.
    pub fn continues(
        &mut self,
        n: &WrittenNote,
        onset: Q,
        can_link: impl FnOnce(H) -> bool,
    ) -> Option<H> {
        if !n.tie_stop {
            return None;
        }
        let key = (n.part, n.staff, n.pitch?);
        let &(head, end) = self.open.get(&key)?;
        if end != onset || !can_link(head) {
            return None;
        }
        if n.tie_start {
            self.open.insert(key, (head, onset + n.duration));
        } else {
            self.open.remove(&key);
        }
        Some(head)
    }

    /// Record `n`, struck at `onset`, as a new attack known as `head`: it
    /// opens a chain if it is tied onwards, and closes any other on its key.
    pub fn attack(&mut self, n: &WrittenNote, onset: Q, head: H) {
        let Some(pitch) = n.pitch else { return };
        let key = (n.part, n.staff, pitch);
        if n.tie_start {
            self.open.insert(key, (head, onset + n.duration));
        } else {
            self.open.remove(&key);
        }
    }
}
