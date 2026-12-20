//! The second phase: settle each measure's time signature, length and
//! repeat count from what the parts wrote.

use crate::{Measure, TimeSig, Q};

/// A measure no part gives a time signature is in the one the measure
/// before it ended in, whichever part wrote it. Parser versions before 3
/// carry the first part's only, which the measures already have.
pub(super) fn carry_time_signatures(
    measures: &mut [Measure],
    declared: &[bool],
    changed: &[Option<TimeSig>],
) {
    for i in 1..measures.len() {
        if !declared[i] {
            measures[i].time = changed[i - 1].unwrap_or(measures[i - 1].time);
        }
    }
}

/// A measure is as long as its time signature says, or as its content if
/// that reaches further. A pickup (an implicit measure) is as long as its
/// content.
pub(super) fn set_lengths(measures: &mut [Measure], content_len: &[Q]) {
    for (m, len) in measures.iter_mut().zip(content_len) {
        let nominal = m.time.measure_len();
        m.duration = if m.implicit {
            if *len > Q::from_integer(0) {
                *len
            } else {
                nominal
            }
        } else if *len > nominal {
            *len
        } else {
            nominal
        };
    }
}

/// Fill in the repeat counts the file leaves implicit: a repeat is played
/// twice, or as many times as its endings are numbered.
pub(super) fn fill_repeat_counts(measures: &mut [Measure]) {
    for i in 0..measures.len() {
        if measures[i].backward_repeat == Some(0) {
            let times = if measures[i].endings.is_empty() {
                2
            } else {
                let mut lo = i;
                while lo > 0 && !measures[lo - 1].endings.is_empty() {
                    lo -= 1;
                }
                let mut hi = i;
                while hi + 1 < measures.len() && !measures[hi + 1].endings.is_empty() {
                    hi += 1;
                }
                let max = (lo..=hi)
                    .flat_map(|k| measures[k].endings.iter().copied())
                    .max()
                    .unwrap_or(2);
                max.max(2)
            };
            measures[i].backward_repeat = Some(times);
        }
    }
}
