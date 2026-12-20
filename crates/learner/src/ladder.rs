//! The acquisition ladder of a segment (docs/DESIGN.md, Hand and tempo
//! variants): its hand and tempo variants as steps, worked through one at a
//! time, and how a take moves it.
//!
//! ```text
//! RH 60 → LH 60 → RH 80 → LH 80 → Both 60 → Both 80 → Both 100
//! ```
//!
//! A one-hand step is left out when that hand has nothing to play in the
//! bars. Right or left hand alone at 100 % are repair steps, off the ladder,
//! for a hand that keeps failing at full tempo.

use eval::Rating;
use score::{Hand, Hands};
use serde::{Deserialize, Serialize};

/// A hand and tempo variant of a segment: which hands, at what share of
/// the target tempo. Both hands at 100 % is the segment itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Step {
    pub hands: Hands,
    pub tempo_percent: u32,
}

impl Step {
    pub const fn new(hands: Hands, tempo_percent: u32) -> Step {
        Step {
            hands,
            tempo_percent,
        }
    }

    /// Both hands at 100 %: the segment itself, the top of the ladder.
    pub const TOP: Step = Step::new(Hands::Both, 100);

    /// Whether this is a repair step: one hand alone at full tempo.
    pub fn is_repair(self) -> bool {
        self.hands != Hands::Both && self.tempo_percent == 100
    }

    fn hand(hand: Hand, tempo_percent: u32) -> Step {
        Step::new(
            match hand {
                Hand::Right => Hands::Right,
                Hand::Left => Hands::Left,
            },
            tempo_percent,
        )
    }
}

impl std::fmt::Display for Step {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let hands = match self.hands {
            Hands::Both => "Both",
            Hands::Right => "RH",
            Hands::Left => "LH",
        };
        write!(f, "{hands} {}%", self.tempo_percent)
    }
}

/// Every step in order of difficulty, repair steps included just below the
/// top: what "higher" and "lower" mean when two steps are compared.
pub(crate) const ORDER: [Step; 9] = [
    Step::new(Hands::Right, 60),
    Step::new(Hands::Left, 60),
    Step::new(Hands::Right, 80),
    Step::new(Hands::Left, 80),
    Step::new(Hands::Both, 60),
    Step::new(Hands::Both, 80),
    Step::new(Hands::Right, 100),
    Step::new(Hands::Left, 100),
    Step::TOP,
];

/// The steps one segment has: those of [`ORDER`] it has a variant for, and
/// always the top, the segment itself.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Ladder {
    steps: Vec<Step>,
}

impl Default for Ladder {
    fn default() -> Self {
        Ladder::new([])
    }
}

/// A graded take as the ladder sees it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Outcome {
    pub rating: Rating,
    /// The hand the take's note errors sit in, if they sit in one.
    pub failing_hand: Option<Hand>,
    /// Whether the take fell apart: most of its notes were not played
    /// right. Only then does a drop go to the bottom of the ladder.
    pub severe: bool,
}

/// Where a take leaves the ladder.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Move {
    pub step: Step,
    /// `Some(true)` when the take suggests wait mode (an `Again` at 60 %),
    /// `Some(false)` when it clears that suggestion, `None` to leave it.
    pub wait: Option<bool>,
}

impl Ladder {
    /// A step's place in order of difficulty ([`ORDER`]): a higher rank is
    /// a harder step, and the repair steps sit just below the top. A step
    /// on no ladder ranks above them all.
    pub fn rank(step: Step) -> usize {
        ORDER.iter().position(|&s| s == step).unwrap_or(ORDER.len())
    }

    /// The ladder of a segment with variants at `steps` (in any order; steps
    /// not on [`ORDER`] are ignored).
    pub fn new(steps: impl IntoIterator<Item = Step>) -> Ladder {
        let mut steps: Vec<Step> = steps
            .into_iter()
            .chain([Step::TOP])
            .filter(|s| Ladder::rank(*s) < ORDER.len())
            .collect();
        steps.sort_by_key(|&s| Ladder::rank(s));
        steps.dedup();
        Ladder { steps }
    }

    /// The ladder's steps from the bottom, repair steps left out.
    pub fn steps(&self) -> impl Iterator<Item = Step> + '_ {
        self.steps.iter().copied().filter(|s| !s.is_repair())
    }

    /// Every step the segment has from the bottom, the repair steps it has
    /// included just below the top: what the player can pick from.
    pub fn all_steps(&self) -> impl Iterator<Item = Step> + '_ {
        self.steps.iter().copied()
    }

    /// Whether the segment has this step (a repair step included).
    pub fn has(&self, step: Step) -> bool {
        self.steps.contains(&step)
    }

    pub fn bottom(&self) -> Step {
        self.steps().next().unwrap_or(Step::TOP)
    }

    /// `step` if the segment has it, or else the nearest step it has: for a
    /// repair step, the same hand at 80 %; for another, the next one up.
    pub fn resolve(&self, step: Step) -> Step {
        if self.has(step) {
            return step;
        }
        if step.is_repair() {
            return self.resolve(Step::new(step.hands, 80));
        }
        self.steps()
            .find(|&s| Ladder::rank(s) >= Ladder::rank(step))
            .unwrap_or(Step::TOP)
    }

    /// The step above `step`: from a repair step, the top.
    pub fn up(&self, step: Step) -> Step {
        if step.is_repair() {
            return Step::TOP;
        }
        self.steps()
            .find(|&s| Ladder::rank(s) > Ladder::rank(step))
            .unwrap_or(Step::TOP)
    }

    /// The step below `step`, or the bottom: from a repair step, the same
    /// hand at 80 % (as [`Ladder::resolve`] gives it).
    pub fn down(&self, step: Step) -> Step {
        if step.is_repair() {
            return self.resolve(Step::new(step.hands, 80));
        }
        self.steps()
            .filter(|&s| Ladder::rank(s) < Ladder::rank(step))
            .last()
            .unwrap_or(self.bottom())
    }

    /// Where an `Again` on `played` sends the ladder: down one step, or to
    /// the failing hand at the same tempo when the errors sit in one hand.
    /// At full tempo that is a repair step, only for a hand that keeps
    /// failing (`persistent`). At 60 % there is nowhere useful to drop to:
    /// the step stays, and wait mode is suggested. That includes both
    /// hands at 60 % with no failing hand: rather than back to a hand alone
    /// at 80 %, which it has passed, it stays and suggests wait mode (the
    /// two rules of docs/DESIGN.md meet there, and wait mode wins).
    pub(crate) fn after_again(
        &self,
        played: Step,
        failing: Option<Hand>,
        persistent: bool,
    ) -> Step {
        let target = match (played.hands, played.tempo_percent, failing) {
            (Hands::Both, 100, Some(h)) if persistent => Step::hand(h, 100),
            (Hands::Both, 100, _) => Step::new(Hands::Both, 80),
            (Hands::Both, t, Some(h)) => Step::hand(h, t),
            (Hands::Both, 80, None) => Step::new(Hands::Both, 60),
            (hands, 100, _) => Step::new(hands, 80),
            (hands, 80, _) => Step::new(hands, 60),
            _ => played,
        };
        self.resolve(target)
    }

    /// Where the ladder stands after a timed, graded take on `played`, from
    /// `current`. `Good` or `Easy` moves up past the step played, `Hard`
    /// up to it, `Again` down from it; a take never moves the ladder the
    /// other way, so practising an easier step does not undo progress and
    /// a failed reach above the current step does not drop it. A repair
    /// step played while not on it leaves the ladder alone. A pass clears
    /// a wait-mode suggestion only at or above the current step.
    pub(crate) fn after_take(
        &self,
        current: Step,
        played: Step,
        take: Outcome,
        persistent: bool,
    ) -> Move {
        if played.is_repair() && played != current {
            return Move {
                step: current,
                wait: None,
            };
        }
        let higher = |a: Step, b: Step| {
            if Ladder::rank(b) > Ladder::rank(a) {
                b
            } else {
                a
            }
        };
        let lower = |a: Step, b: Step| {
            if Ladder::rank(b) < Ladder::rank(a) {
                b
            } else {
                a
            }
        };
        let clears = (Ladder::rank(played) >= Ladder::rank(current)).then_some(false);
        match take.rating {
            Rating::Good | Rating::Easy => Move {
                step: higher(current, self.up(played)),
                wait: clears,
            },
            Rating::Hard => Move {
                step: higher(current, self.resolve(played)),
                wait: clears,
            },
            Rating::Again => Move {
                step: lower(
                    current,
                    self.after_again(played, take.failing_hand, persistent),
                ),
                wait: (played.tempo_percent <= 60).then_some(true),
            },
        }
    }

    /// The step a cold probe that was not clean points to: the bottom if it
    /// fell apart, else the failing hand, or both hands, a step or two
    /// below the top.
    pub(crate) fn entry(&self, probe: Outcome) -> Step {
        if probe.severe {
            return self.bottom();
        }
        let tempo = if probe.rating == Rating::Again {
            60
        } else {
            80
        };
        self.resolve(match probe.failing_hand {
            Some(h) => Step::hand(h, tempo),
            None => Step::new(Hands::Both, tempo),
        })
    }

    /// The first step of the repair mini-block after a lapse: the failing
    /// hand alone at full tempo, else both hands at 80 %; the bottom only
    /// if the review fell apart. Unlike on the ladder, the hand's repair
    /// step comes on the first failure: the segment had graduated, so a
    /// hand failing it cold is a hand that keeps failing.
    pub(crate) fn repair(&self, lapse: Outcome) -> Step {
        if lapse.severe {
            return self.bottom();
        }
        self.resolve(match lapse.failing_hand {
            Some(h) => Step::hand(h, 100),
            None => Step::new(Hands::Both, 80),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RH60: Step = Step::new(Hands::Right, 60);
    const LH60: Step = Step::new(Hands::Left, 60);
    const RH80: Step = Step::new(Hands::Right, 80);
    const LH80: Step = Step::new(Hands::Left, 80);
    const B60: Step = Step::new(Hands::Both, 60);
    const B80: Step = Step::new(Hands::Both, 80);
    const RH100: Step = Step::new(Hands::Right, 100);
    const LH100: Step = Step::new(Hands::Left, 100);
    const B100: Step = Step::TOP;

    fn full() -> Ladder {
        Ladder::new(ORDER)
    }

    fn take(rating: Rating) -> Outcome {
        Outcome {
            rating,
            failing_hand: None,
            severe: false,
        }
    }

    fn failing(rating: Rating, h: Hand) -> Outcome {
        Outcome {
            failing_hand: Some(h),
            ..take(rating)
        }
    }

    #[test]
    fn the_ladder_runs_hands_apart_then_together() {
        assert_eq!(
            full().steps().collect::<Vec<_>>(),
            [RH60, LH60, RH80, LH80, B60, B80, B100]
        );
        let mut at = full().bottom();
        let mut seen = vec![at];
        while at != B100 {
            at = full().after_take(at, at, take(Rating::Good), false).step;
            seen.push(at);
        }
        assert_eq!(seen, full().steps().collect::<Vec<_>>());
    }

    #[test]
    fn a_hand_with_nothing_to_play_is_left_out() {
        // No left-hand notes: no left-hand variants.
        let l = Ladder::new([RH60, RH80, RH100, B60, B80]);
        assert_eq!(l.steps().collect::<Vec<_>>(), [RH60, RH80, B60, B80, B100]);
        assert_eq!(l.up(RH60), RH80);
        assert_eq!(l.resolve(LH60), RH80, "the next step up");
        assert_eq!(l.resolve(LH100), B60, "the hand at 80 %, then up");
        // A segment without variants has only itself.
        assert_eq!(Ladder::default().bottom(), B100);
    }

    #[test]
    fn down_is_one_step_lower_and_a_repair_step_drops_to_its_hand_at_80() {
        let l = full();
        assert_eq!(l.down(B100), B80);
        assert_eq!(l.down(B60), LH80);
        assert_eq!(l.down(LH60), RH60);
        assert_eq!(l.down(RH60), RH60, "the bottom stays");
        assert_eq!(l.down(RH100), RH80);
        assert_eq!(l.down(LH100), LH80);
        let l = Ladder::new([RH60, RH80, RH100, B60, B80]);
        assert_eq!(l.down(B60), RH80);
    }

    #[test]
    fn hard_stays_good_and_easy_step_up() {
        let l = full();
        assert_eq!(
            l.after_take(RH80, RH80, take(Rating::Hard), false).step,
            RH80
        );
        assert_eq!(
            l.after_take(RH80, RH80, take(Rating::Good), false).step,
            LH80
        );
        assert_eq!(
            l.after_take(RH80, RH80, take(Rating::Easy), false).step,
            LH80
        );
        assert_eq!(
            l.after_take(B100, B100, take(Rating::Good), false).step,
            B100
        );
    }

    #[test]
    fn again_steps_down_or_to_the_failing_hand() {
        let l = full();
        assert_eq!(l.after_take(B80, B80, take(Rating::Again), false).step, B60);
        assert_eq!(
            l.after_take(RH80, RH80, take(Rating::Again), false).step,
            RH60
        );
        let left = failing(Rating::Again, Hand::Left);
        assert_eq!(l.after_take(B80, B80, left, false).step, LH80);
        // At full tempo the hand alone is a repair step, for a hand that
        // keeps failing; the first time, both hands go down a step.
        assert_eq!(l.after_take(B100, B100, left, false).step, B80);
        assert_eq!(l.after_take(B100, B100, left, true).step, LH100);
        // From a repair step: up to the top, or down to the hand at 80 %.
        assert_eq!(
            l.after_take(LH100, LH100, take(Rating::Good), false).step,
            B100
        );
        assert_eq!(
            l.after_take(LH100, LH100, take(Rating::Again), false).step,
            LH80
        );
    }

    #[test]
    fn again_at_60_suggests_wait_mode() {
        let l = full();
        let m = l.after_take(LH60, LH60, take(Rating::Again), false);
        assert_eq!(
            m,
            Move {
                step: LH60,
                wait: Some(true)
            }
        );
        let m = l.after_take(B60, B60, take(Rating::Again), false);
        assert_eq!(
            m,
            Move {
                step: B60,
                wait: Some(true)
            }
        );
        let m = l.after_take(B60, B60, failing(Rating::Again, Hand::Right), false);
        assert_eq!(
            m,
            Move {
                step: RH60,
                wait: Some(true)
            }
        );
        // A pass on an easier step leaves the suggestion.
        assert_eq!(
            l.after_take(LH60, RH60, take(Rating::Good), false).wait,
            None
        );
        // Higher up it does not, and a pass clears the suggestion.
        assert_eq!(
            l.after_take(B80, B80, take(Rating::Again), false).wait,
            None
        );
        assert_eq!(
            l.after_take(LH60, LH60, take(Rating::Hard), false).wait,
            Some(false)
        );
    }

    #[test]
    fn a_take_off_the_current_step_never_moves_it_the_wrong_way() {
        let l = full();
        // A clean take above the step moves up past it; a failed one there
        // leaves the step.
        assert_eq!(l.after_take(RH60, B60, take(Rating::Good), false).step, B80);
        assert_eq!(l.after_take(RH60, B60, take(Rating::Hard), false).step, B60);
        assert_eq!(
            l.after_take(RH60, B80, take(Rating::Again), false).step,
            RH60
        );
        // A clean take below it leaves it; a failed one there drops to it.
        assert_eq!(l.after_take(B80, RH60, take(Rating::Good), false).step, B80);
        assert_eq!(
            l.after_take(B80, RH80, take(Rating::Again), false).step,
            RH60
        );
        // A repair step played while not on it is ignored.
        assert_eq!(
            l.after_take(B60, RH100, take(Rating::Good), false).step,
            B60
        );
    }

    #[test]
    fn a_probe_enters_where_its_findings_point() {
        let l = full();
        assert_eq!(l.entry(take(Rating::Hard)), B80);
        assert_eq!(l.entry(take(Rating::Again)), B60);
        assert_eq!(l.entry(failing(Rating::Hard, Hand::Right)), RH80);
        assert_eq!(l.entry(failing(Rating::Again, Hand::Left)), LH60);
        let fell_apart = Outcome {
            severe: true,
            ..take(Rating::Again)
        };
        assert_eq!(l.entry(fell_apart), RH60);
    }

    #[test]
    fn a_lapse_repairs_near_the_top_unless_it_fell_apart() {
        let l = full();
        assert_eq!(l.repair(take(Rating::Again)), B80);
        assert_eq!(l.repair(failing(Rating::Again, Hand::Left)), LH100);
        let fell_apart = Outcome {
            severe: true,
            ..take(Rating::Again)
        };
        assert_eq!(l.repair(fell_apart), RH60);
        // Without the hand's repair variant: the hand at 80 %.
        let l = Ladder::new([RH60, LH60, RH80, LH80, B60, B80]);
        assert_eq!(l.repair(failing(Rating::Again, Hand::Left)), LH80);
    }
}
