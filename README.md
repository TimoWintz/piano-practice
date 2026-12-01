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

## Start with the included pieces

Eight public-domain and openly licensed pieces at levels 1 and 2 (Diabelli
op. 149, the Anna Magdalena minuets, Schumann op. 68 nos. 1–2) come with
practice segments already defined:

```bash
piano repertoire list
piano repertoire add bach-anh114
piano score 1                         # the score in your browser, bars 1–4 highlighted
piano record 1 --cold --label         # count-in, play, then answer two questions
```

See [repertoire/README.md](repertoire/README.md) for the sources, licences
and what the practice editions leave out.

## Use

```bash
piano import piece.musicxml              # also .mxl; prints bars, tempo, unsupported notation
piano bars piece.musicxml                # unfolded bar order with repeat passes
piano segment add piece.musicxml 5-8 --name "B section" --tempo 92
piano ports                              # list MIDI inputs and outputs
piano score 1                            # see the segment's bars highlighted in the score
piano record 1 --cold                    # count-in, play, then press Enter (or stop for 4 s)
piano grade 1 take.json --cold           # same pipeline, from a take file
piano replay 7                           # re-evaluate take 7 and compare with what was stored
piano show 7                             # print the stored report
piano takes
piano export 7 take7.json
```

- **Bars**: `5-8` runs from the first visit of bar 5 to the next visit of
  bar 8. Bars inside a repeated section are played once, and a range that
  runs past a repeat sign includes the repeat. `1-16.2` covers both passes of
  a repeated bars 1–16, `1.2-4.2` picks pass 2 only,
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

## Recording a take

`piano record SEGMENT` first says where the segment starts and which notes
come first:

```
Segment 2: Minuet in G major, BWV Anh. 114, bars 5–8, first time
3/4 at 104 quarter notes per minute; count-in: one bar (3 beats)
First notes at bar 5 beat 1 (pass 1): RH C5 · LH A3
Recording starts now. Press Enter when you have finished, or stop playing for 4 s.
  1 2 3  play!
```

Once the MIDI input is open, it counts in one bar at the target tempo, on
screen and with clicks sent to the piano. Start on the beat after the last
count; if you start early, the notes are still recorded.

- `--count-in N` changes the number of bars (0 for none).
- `--click piano` (the default) plays a short high note that any digital
  piano can sound. `--click drums` uses a General MIDI woodblock on channel
  10, and `--click off` counts on screen only.
- `--click-port` picks the MIDI output; by default it is the output named
  like the input.
- `--metronome` keeps clicking while you play. That is guidance, so the
  take is not a cold review.
- If the piano echoes the clicks back, they are left out of the take.

### Without a piano: the computer keyboard

`piano record 1 --keyboard` turns the computer keyboard into a small piano,
to try the whole loop without MIDI. It works in builds without the `live`
feature too.

```
Computer keyboard (AZERTY):
     s d   g h j   l m
    w x c v b n , ; : !  C3–E4
     é "   ( - è   ç à
    a z e r t y u i o p  C4–E5
←/→ change the octave and the space bar is the sustain pedal.
```

- The keys start at the C at or below the segment's lowest note; ←/→ (or
  ↓/↑) move them by an octave.
- `--layout azerty` (the default), `qwerty` or `qwertz`.
- Enter or Esc ends the take, as does the silence timeout; Ctrl+C cancels it.
- Every note has velocity 80. With a MIDI output (`--click-port`, or the
  only one there is, such as Microsoft GS Wavetable Synth on Windows), you
  hear your notes and the count-in.
- Note lengths need key releases. Windows reports them; elsewhere only
  terminals with the kitty keyboard protocol do (kitty, WezTerm, foot,
  Ghostty, Alacritty, recent iTerm2). In other terminals every note lasts
  250 ms and the pedal toggles.
- Takes are saved with source `keyboard`. To keep them out of your real
  log, pass `--db scratch.sqlite3`.

## Seeing the score

`piano score SEGMENT` writes a page next to the event log and opens it in
your browser. It shows the whole score with every bar numbered and the
segment's bars highlighted. The page engraves the MusicXML with
[Verovio](https://www.verovio.org) 6.4.1, loaded from jsDelivr, so it needs a
connection the first time. For the starter pieces it also links the full
Mutopia edition as a PDF, with slurs, dynamics and ornaments.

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
repertoire/     starter pieces: Mutopia sources, MusicXML, segments, build.py
```

The `learner` and `planner` crates come with milestone 2.

MusicXML is read with `roxmltree` instead of the `musicxml` crate named in the
design. A small reader of our own makes it easier to report exactly which
notation the levels 1–3 evaluator does not handle.

## Validating milestone 1

Milestone 1 is done when grading from MIDI agrees with your own judgement.
Two commands cover it:

```bash
piano record 1 --cold --label     # play, then answer two questions before the report
piano validate                    # every check at once, run from the repository
```

**`--label`** (on `record` or `grade`) asks, right after the take and before
the report:

```
Your grade: [a]gain, [h]ard, [g]ood, [e]asy, or [s]kip labelling: h
Slips you noticed, one per line; an empty line when done.
  > 5 wrong
  > 6:1 hes
  >
```

A slip is the bar, an optional `:beat`, and what happened: `wrong`,
`missed`, `extra`, `pitch` (any of those three, if you are not sure which),
`hes`, `stop` or `restart`. Write `5.2` for bar 5 on its second pass. A bar
alone is enough, and a beat matches within half a beat. Labels go into the
event log, and every fourth labelled take is held out for the final check
automatically.

**`piano validate`** prints one summary:

- the controlled corpus (`corpus/`, 19 synthetic cases)
- the replay of every stored take, which must reproduce its stored
  evaluation exactly
- agreement on the tuning takes: grades that match yours, the slips you
  noted that were found, and findings you did not note per take, each
  against its acceptance threshold
- every take where you and the evaluator differ, and what to do next

Try other grading thresholds on the tuning takes with
`piano validate --thresholds t.json`. When the tuning takes pass and at
least 3 takes are held out, run `piano validate --final` once. It opens the
held-out takes and gives the verdict for moving on to scheduling. Every run
is recorded, and a later final check says it is no longer blind.

The default acceptance thresholds: at least 8 tuning and 3 held-out takes,
80% grade agreement, 85% of noted slips found, and at most 0.5 unnoted
findings per take. Change them with `--acceptance a.json` (fields
`min_tuning_takes`, `min_held_out_takes`, `grade_agreement`, `event_recall`,
`unnoted_findings_per_take`, `beat_tolerance`), but before the final check.

`cargo test` runs the unit tests, the corpus and the replay checks end to
end. See [corpus/README.md](corpus/README.md) for the controlled case
format.
