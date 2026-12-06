#!/usr/bin/env bash
# Regenerate the synthetic takes of the controlled corpus.
# Usage: corpus/generate.sh   (from the repository root)
set -euo pipefail
cd "$(dirname "$0")"
PIANO=${PIANO:-"cargo run -q --bin piano --"}
FIVE=scores/five_finger_c.musicxml
REP=scores/repeat_endings.musicxml
synth() { $PIANO synth "$@"; }

# Five-finger study, all 5 bars, target 100 bpm.
synth $FIVE all --tempo 100 --jitter-ms 8 --seed 1 -o takes/clean.json
synth $FIVE all --tempo 112 --jitter-ms 4 --seed 2 -o takes/clean_fast.json
synth $FIVE all --tempo 100 --jitter-ms 8 --seed 3 --wrong 3:2=F4 -o takes/wrong_note.json
synth $FIVE all --tempo 100 --jitter-ms 8 --seed 4 --miss 1:3 -o takes/missed_note.json
synth $FIVE all --tempo 100 --jitter-ms 8 --seed 5 --extra 2:3+150=A4 -o takes/extra_note.json
synth $FIVE all --tempo 100 --jitter-ms 8 --seed 6 --wrong 2:1/L=F3 -o takes/wrong_chord_note.json
synth $FIVE all --tempo 100 --jitter-ms 8 --seed 7 --pause 2:3=600 -o takes/hesitation.json
synth $FIVE all --tempo 75 --jitter-ms 8 --seed 8 -o takes/slower.json
synth $FIVE all --tempo 100 --jitter-ms 8 --seed 9 --stop-at 4:1 -o takes/stop.json
synth $FIVE all --tempo 100 --jitter-ms 8 --seed 10 --pause 3:2=4000 -o takes/stop_midway.json
synth $FIVE all --tempo 100 --jitter-ms 8 --seed 11 --restart-at 3:1 -o takes/restart.json
synth $FIVE all --tempo 100 --jitter-ms 5 --seed 12 --spread 2:1/L=35 --spread 5:1/R=30 -o takes/spread_chord.json
synth $FIVE 4-4 --tempo 140 --jitter-ms 6 --seed 13 -o takes/fast_notes.json
synth $FIVE all --tempo 100 --jitter-ms 8 --seed 14 --wrong 1:2=E4 --miss 3:3 --extra 4:3+100=C5 -o takes/many_errors.json
synth $FIVE all --tempo 100 --jitter-ms 8 --seed 15 --disconnect-ms 4500 -o takes/disconnect_five.json

# Gap cases: the segment's edges, slips next to each other or to a
# matching pitch, one hand alone, a slower variant, threshold boundaries,
# and a missed note among repeated pitches.
synth $FIVE all --tempo 100 --jitter-ms 8 --seed 31 --wrong 1:1/R=C#4 -o takes/first_note_wrong.json
synth $FIVE all --tempo 100 --jitter-ms 8 --seed 32 --miss 5:1/R -o takes/last_note_missed.json
synth $FIVE all --tempo 100 --jitter-ms 8 --seed 33 --wrong 1:2=D#4 --miss 1:3 -o takes/adjacent_errors.json
synth $FIVE all --tempo 100 --jitter-ms 8 --seed 34 --wrong 1:2=E4 -o takes/wrong_is_next_pitch.json
synth $FIVE all --tempo 100 --jitter-ms 8 --seed 35 --hands left --wrong 3:1/L=A2 -o takes/left_hand_alone.json
synth $FIVE all --tempo 60 --jitter-ms 8 --seed 36 --miss 2:3/R -o takes/slow_variant_missed.json
synth $FIVE all --tempo 100 --jitter-ms 8 --seed 37 --pause 3:2=200 -o takes/pause_below_hesitation.json
synth $FIVE all --tempo 100 --jitter-ms 8 --seed 38 --pause 3:2=330 -o takes/pause_above_hesitation.json
synth $FIVE all --tempo 100 --jitter-ms 8 --seed 39 --pause 2:3=600 --pause 4:3=600 -o takes/two_hesitations.json
synth $FIVE all --tempo 100 --jitter-ms 8 --seed 40 --wrong 1:2=D#4 --miss 4:3 -o takes/two_pitch_errors.json
synth $FIVE all --tempo 95 --jitter-ms 8 --seed 41 -o takes/tempo_just_under_good.json
synth $FIVE all --tempo 99 --jitter-ms 8 --seed 42 -o takes/tempo_just_over_good.json
synth $FIVE all --tempo 57 --jitter-ms 8 --seed 43 -o takes/tempo_under_passing.json
synth $FIVE all --tempo 100 --jitter-ms 8 --seed 44 --miss 4:1.25 -o takes/repeated_pitch_missed.json

# Repeat study, unfolded 1 2 3 | 1 2 4 5, target 90 bpm.
synth $REP all --tempo 90 --jitter-ms 8 --seed 21 -o takes/repeat_clean.json
synth $REP all --tempo 90 --jitter-ms 8 --seed 22 --wrong 2:2@2=G4 -o takes/repeat_second_pass.json
synth $REP all --tempo 90 --jitter-ms 8 --seed 23 --disconnect-ms 6000 -o takes/repeat_disconnect.json
synth $REP all --tempo 90 --jitter-ms 8 --seed 24 --restart-at 2:3@2 --restart-from 1:1@2 -o takes/repeat_restart.json
