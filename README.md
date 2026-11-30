# piano-practice

A piano practice app that grades MIDI performances against a score and, in
later milestones, schedules practice with a spaced-repetition memory model.
See [docs/DESIGN.md](docs/DESIGN.md) for the design.

This is **milestone 1, the command-line loop**: load a MusicXML piece, pick a
segment, capture or replay a take, and print a report that locates errors by
bar, beat and repeat pass. Each take and its evaluation are saved in an
append-only SQLite log.

## Build

```bash
cargo build --release
```

The binary is `target/release/piano`. On Windows and macOS nothing else is
needed. On Linux, live MIDI capture needs the ALSA headers (`libasound2-dev`);
without them, build with `--no-default-features` to get everything except
`record` and `ports`.

## Use

```bash
piano import piece.musicxml              # also .mxl; prints bars, tempo, unsupported notation
piano bars piece.musicxml                # unfolded bar order with repeat passes
piano segment add piece.musicxml 5-8 --name "B section" --tempo 92
piano ports                              # list MIDI inputs
piano record 1 --cold                    # play, then press Enter (or stop for 4 s)
piano grade 1 take.json --cold           # same pipeline, from a take file
piano replay 7                           # re-evaluate take 7 and compare with what was stored
piano show 7                             # print the stored report
piano takes
piano export 7 take7.json
```

- **Bars**: `5-8` runs from the first visit of bar 5 to the last visit of bar 8,
  so a repeated section includes both passes. `1.2-4.2` picks pass 2 only,
  `u3-u6` gives unfolded bars, and `all` gives the whole piece.
- **Tempo** is always in quarter notes per minute.
- **A segment is identified by its bars.** Adding the same bars again with
  another `--name` or `--tempo` is refused, because the log is append-only.
  Pass `--tempo` to `record` or `grade` to practise at another tempo.
- **The log** lives in the platform data directory (for example
  `%APPDATA%\piano-practice\piano.sqlite3` on Windows). Override it with
  `--db PATH` or `PIANO_DB`.
- **Cold attempts**: `--cold` marks a take as a cold review. It counts only if
  it is graded and its bars were not already played earlier that practice
  day (days roll over at 4 a.m.).
- **Thresholds**: `--thresholds file.json` overrides any of the detection and
  grading thresholds in `eval::Thresholds`. They are stored with every
  evaluation.
- `--json` on `grade`, `record`, `check`, `replay` and `show` prints the full
  evaluation.

`piano check score.musicxml 1-4 take.json` evaluates a take without touching the log.

## What the report contains

- wrong, missed and extra notes, with bar, beat, pass and hand
- hesitations (gaps longer than written at the local tempo, rests included),
  stops and restarts
- tempo while playing and with pauses, against the target
- timing unevenness around the local tempo, hand synchrony, chord spread
- note lengths, velocity per hand, staccato held too long, pedal (CC 64)
- the grade (Again, Hard, Good, Easy) with its reasons, or why the take is
  ungraded (a capture failure such as a disconnect, or no notes)

## Layout

```
crates/score    MusicXML import, note and occurrence IDs, hands, repeats, segments
crates/midi_io  timestamped takes, take files, live capture (midir)
crates/eval     alignment, metrics, rating
crates/store    append-only SQLite event log
apps/cli        the `piano` binary
corpus/         replay corpus: scores, takes, annotated cases
```

The `learner` and `planner` crates come with milestone 2.

MusicXML is read with `roxmltree` instead of the `musicxml` crate named in the
design. A small reader of our own makes it easier to report exactly which
notation the levels 1–3 evaluator does not handle.

## Acceptance checks

```bash
cargo test                   # unit tests, plus the corpus and replay checks end to end
piano corpus corpus          # the replay corpus on its own
```

See [corpus/README.md](corpus/README.md) for the case format and for adding
real takes with the player's own grades.
