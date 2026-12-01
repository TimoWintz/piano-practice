//! Repeat unfolding: forward/backward repeat barlines and numbered endings.

use crate::{Measure, UnfoldedMeasure, Q};

pub(crate) fn unfold(measures: &[Measure]) -> (Vec<UnfoldedMeasure>, Vec<Q>) {
    let mut out = Vec::new();
    let mut i = 0usize;
    let mut repeat_start = 0usize;
    let mut pass = 1u32;
    let mut in_endings = false;
    // Guard against malformed repeat structures.
    let limit = measures.len() * 16 + 16;
    while i < measures.len() && out.len() < limit {
        let m = &measures[i];
        if m.forward_repeat && i != repeat_start {
            repeat_start = i;
            pass = 1;
        }
        if m.endings.is_empty() {
            if in_endings {
                // Left the endings block: a new section starts here.
                in_endings = false;
                repeat_start = i;
                pass = 1;
            }
        } else {
            in_endings = true;
            if !m.endings.contains(&pass) {
                i += 1;
                continue;
            }
        }
        out.push(UnfoldedMeasure {
            index: out.len(),
            measure: i,
            pass,
        });
        if let Some(times) = m.backward_repeat {
            if pass < times.max(2) {
                pass += 1;
                in_endings = false;
                i = repeat_start;
                continue;
            }
            if m.endings.is_empty() {
                repeat_start = i + 1;
                pass = 1;
            }
        }
        i += 1;
    }
    let mut starts = Vec::with_capacity(out.len());
    let mut acc = Q::from_integer(0);
    for u in &out {
        starts.push(acc);
        acc += measures[u.measure].duration;
    }
    (out, starts)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::TimeSig;

    fn m(i: usize) -> Measure {
        Measure {
            index: i,
            number: (i + 1).to_string(),
            time: TimeSig {
                beats: 4,
                beat_type: 4,
            },
            duration: Q::from_integer(4),
            implicit: false,
            forward_repeat: false,
            backward_repeat: None,
            endings: vec![],
        }
    }

    fn order(ms: &[Measure]) -> Vec<(usize, u32)> {
        unfold(ms)
            .0
            .iter()
            .map(|u| (u.measure + 1, u.pass))
            .collect()
    }

    #[test]
    fn no_repeats() {
        let ms: Vec<_> = (0..3).map(m).collect();
        assert_eq!(order(&ms), vec![(1, 1), (2, 1), (3, 1)]);
    }

    #[test]
    fn simple_repeat_without_forward_barline() {
        let mut ms: Vec<_> = (0..3).map(m).collect();
        ms[1].backward_repeat = Some(2);
        assert_eq!(order(&ms), vec![(1, 1), (2, 1), (1, 2), (2, 2), (3, 1)]);
    }

    #[test]
    fn two_sections() {
        let mut ms: Vec<_> = (0..4).map(m).collect();
        ms[0].backward_repeat = Some(2);
        ms[1].forward_repeat = true;
        ms[3].backward_repeat = Some(2);
        assert_eq!(
            order(&ms),
            vec![
                (1, 1),
                (1, 2),
                (2, 1),
                (3, 1),
                (4, 1),
                (2, 2),
                (3, 2),
                (4, 2)
            ]
        );
    }

    #[test]
    fn first_and_second_endings() {
        let mut ms: Vec<_> = (0..5).map(m).collect();
        ms[0].forward_repeat = true;
        ms[2].endings = vec![1];
        ms[2].backward_repeat = Some(2);
        ms[3].endings = vec![2];
        assert_eq!(
            order(&ms),
            vec![(1, 1), (2, 1), (3, 1), (1, 2), (2, 2), (4, 2), (5, 1)]
        );
        let (_, starts) = unfold(&ms);
        assert_eq!(starts[6], Q::from_integer(24));
    }

    #[test]
    fn three_endings() {
        let mut ms: Vec<_> = (0..4).map(m).collect();
        ms[1].endings = vec![1, 2];
        ms[1].backward_repeat = Some(3);
        ms[2].endings = vec![3];
        assert_eq!(
            order(&ms),
            vec![(1, 1), (2, 1), (1, 2), (2, 2), (1, 3), (3, 3), (4, 1)]
        );
    }
}
