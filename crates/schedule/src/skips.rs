//! `Next item` skips an item for the rest of the practice day
//! (docs/DESIGN.md, Transparent choices and escape hatches). The planner
//! keeps no state between sessions, so the day's skips are kept here, in
//! the profile's own state (the log's `meta` table, not the event log),
//! and handed to every session started that practice day.

use anyhow::Result;
use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use store::Store;

/// The `meta` key the day's skips are kept under.
const KEY: &str = "auto_schedule_skips";

#[derive(Debug, Default, PartialEq, Serialize, Deserialize)]
struct Stored {
    day: Option<NaiveDate>,
    items: BTreeSet<i64>,
}

fn stored(st: &Store) -> Stored {
    // What cannot be read is no skip: nothing is lost but a convenience.
    st.meta_value(KEY)
        .ok()
        .flatten()
        .and_then(|v| serde_json::from_str(&v).ok())
        .unwrap_or_default()
}

/// The base items skipped on practice day `day`; none once the day is
/// over.
pub fn load(st: &Store, day: NaiveDate) -> BTreeSet<i64> {
    let s = stored(st);
    if s.day == Some(day) {
        s.items
    } else {
        BTreeSet::new()
    }
}

/// Keep `items` as skipped on `day`, with those skipped earlier that day.
/// Another day's skips are dropped.
pub fn save(st: &Store, day: NaiveDate, items: &BTreeSet<i64>) -> Result<()> {
    let mut all = load(st, day);
    all.extend(items.iter().copied());
    let s = Stored {
        day: Some(day),
        items: all,
    };
    st.set_meta_value(KEY, &serde_json::to_string(&s)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn day(d: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 12, d).unwrap()
    }

    #[test]
    fn skips_last_for_their_practice_day() {
        let st = Store::open_in_memory().unwrap();
        assert!(load(&st, day(10)).is_empty());
        save(&st, day(10), &[3, 5].into()).unwrap();
        // A second session the same day adds to them.
        save(&st, day(10), &[7].into()).unwrap();
        assert_eq!(load(&st, day(10)), [3, 5, 7].into());
        // The next practice day starts afresh, and forgets the old day.
        assert!(load(&st, day(11)).is_empty());
        save(&st, day(11), &[9].into()).unwrap();
        assert_eq!(load(&st, day(11)), [9].into());
        assert!(load(&st, day(10)).is_empty());
    }

    #[test]
    fn unreadable_skips_are_none() {
        let st = Store::open_in_memory().unwrap();
        st.set_meta_value(KEY, "not json").unwrap();
        assert!(load(&st, day(10)).is_empty());
        save(&st, day(10), &[1].into()).unwrap();
        assert_eq!(load(&st, day(10)), [1].into());
    }
}
