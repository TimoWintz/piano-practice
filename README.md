# piano-practice

A piano practice app that grades MIDI performances against a score and
schedules practice with a spaced-repetition memory model.
See [docs/DESIGN.md](docs/DESIGN.md) for the design.

**Milestone 2** adds scheduling: the desktop app opens on **Auto
schedule**, which fills the time you have today, and keeps **Free play**
beside it; `piano status`, `piano plan` and `piano piece status` inspect
and steer it from the command line (see *Auto schedule* below).

This is **milestone 1**, now done and validated: load a MusicXML piece,
pick a segment, capture or replay a take, and get a report that locates
errors by bar, beat and repeat pass. Each take and its evaluation are saved
in an append-only SQLite log.
There are two ways in, sharing that log:

- the **desktop app** (`apps/desktop`): the segment on its score, Record
  with a count-in, your own grade and slips clicked on the score, then the
  report with wrong and missed notes coloured on the notation;
- the **`piano` command line**: the same loop, plus importing scores,
  defining segments, replay and validation.

## Build

```bash
cargo build --release
```

The binary is `target/release/piano`. On Windows and macOS nothing else is
needed. On Linux, live MIDI capture needs the ALSA headers (`libasound2-dev`);
without them, build with `--no-default-features` to get everything except
`record` and `ports`.

## Install with cargo

Cargo can build and install both programs straight from GitHub, with no
clone. This is the simplest way onto Windows: install Rust with
[rustup](https://rustup.rs) (it offers the Visual Studio C++ build tools
if they are missing), then, in a terminal:

```bash
cargo install --git https://github.com/TimoWintz/piano-practice piano-cli
```

That puts `piano.exe` in `%USERPROFILE%\.cargo\bin`, which rustup has
already added to `PATH`. For the desktop app, install Node.js 20 or later
too, then:

```bash
cargo install --git https://github.com/TimoWintz/piano-practice piano-desktop --features tauri/custom-protocol
```

The feature embeds the window in `piano-desktop.exe`, building it with
Vite on the way (see *Desktop app* below), so the one file is the whole
app. It needs the WebView2 runtime, which Windows 10 and 11 already have.
The repertoire's scores are built into both programs, and your log goes
where it does for any other build (`%APPDATA%\piano-practice` on
Windows, see *Use*).

Run the same command again to update to the latest commit, and
`cargo uninstall piano-cli` (or `piano-desktop`) to remove one. The same
commands work on macOS and Linux, with the Linux headers listed above and
below.

## Desktop app

Needs Node.js 20 or later as well as Rust. On Windows and macOS nothing else
is needed. On Linux, install the WebKitGTK and ALSA headers first
(`libwebkit2gtk-4.1-dev libgtk-3-dev libasound2-dev`).

```bash
cd apps/desktop
npm install
npm run tauri dev       # or `npm run tauri build` for an installer
```

Or with cargo alone, after `npm install` in `apps/desktop` (it runs `npm ci`
itself if `node_modules` is missing):

```bash
cargo run -p piano-desktop --features tauri/custom-protocol
```

That feature embeds the window in the binary, and the crate's build script
builds it with Vite first whenever its sources changed. Without the feature
the binary loads the window from the Vite dev server, so run `npm run dev`
in `apps/desktop` alongside.

The window is made for a touchscreen as much as for a mouse: large
buttons, no typing except in the optional search box, and several fingers
at once on the on-screen piano.

The window has two modes over one log, switched at the top of their home
screens: **Auto schedule** (where it opens, see below) and **Free play**.
Free play has two screens, so that each shows only what it is for.
**The pieces** come first: every piece in the repertoire, as cards, with
a search box and, folded behind **Filters**, level, tag and order. Tapping
a piece not added yet previews it: its score, with the segments adding it
would define as tabs above it, each shaded on the score when tapped;
**Add this piece** defines them. Tapping an added piece opens **its
practice**: the score, with the segments as tabs above it (the one you last
opened is open), and beside it one panel. **‹ Pieces** goes back; the
gear opens **Settings** (below). The panel starts with the segment's
**hand and tempo variants**, as two rows of buttons: *Hands* (both, right
or left) and *Speed* (60 %, 80 % or 100 % of the target tempo). Each
variant is practised and tracked on its own, and a dot in a grade's
colour shows how the last take went; a one-hand variant greys the other
hand on the score and does not expect it (see *Hand and tempo variants* in
[docs/DESIGN.md](docs/DESIGN.md)). In a duet, or a piece with a teacher's
part, the other part is greyed too: you play the *primo*, or the first
part. Under them, where the segment starts and
its first notes, then:

1. **Record** (or Space) counts in one bar, on screen and with clicks sent
   to the piano, and records while you play. For the take the score fills
   the window, engraved larger, showing two lines that never scroll: the
   one you are on and the next. Once you reach the lower one, the line
   after it takes the finished line's place above, so your eye goes down,
   then back up. A strip above the score shows the count, the bar you
   are at (also marked on the score) and Stop. It follows your playing at your own
   speed, without stalling on a wrong note, waiting while you pause and
   going back with you when you replay a passage after a slip; with the
   metronome on, it keeps to the tempo instead. The take ends by itself
   one beat after the segment's last bar, at your speed, or sooner when you
   press Stop (or Space) or stop playing for 4 s. The tempo (− and +,
   held to step on), the count-in, *Cold attempt* and a metronome are
   under **Take options** in the panel, folded under a line that says what
   they are set to.
   **Wait mode**, also under Take options, is for learning new notes: no
   count-in, metronome or time limit; the score lights the note or chord
   it waits for (and the keys, on the computer keyboard's piano), moves on
   once all its keys are pressed, and flashes a wrong key red without
   failing the take (grace notes are not waited for, and their keys are
   let pass). It ends once the last onset is played and let go (2 s at
   most) and is saved ungraded, never a cold review: a pass played
   through counts every bar, one stopped early only the bars it reached.
2. **The report** comes straight after, with the grade and **Record
   again** first. It colours wrong notes red and missed ones orange, marks
   extra notes, pauses, stops and restarts above the bar, and lists every
   finding; tap one to find it on the score, or tap a coloured note or
   marker to find its finding. Timing and the full report are folded below.
   Earlier takes reopen from the panel.
3. **Anything wrong?** If the evaluator got something wrong, correct it in
   the report: **✗** beside a finding that was not a mistake, or *Missed a
   slip?* and a tap on the note (or the bar). Each correction is saved at
   once; a report left alone saves nothing.
4. **Report** saves the take for a closer look: pick the grade you would
   give (optional, saved at once as a correction), write a comment, and
   **Save report**. It writes one text file to `reports/` in the data
   directory (beside the log `$PIANO_DB` names, if set), and the window
   shows where, with **Open folder**. Every profile's reports go in the
   same folder, with the profile's id in the file name. The file holds the piece, segment,
   hands, tempo and take settings; your comment and grade; the full report,
   every finding with its bar, beat and pass, and the evaluation with its
   metrics as JSON (the comment's lines start with `> `); and the captured MIDI, listed in words and as a
   `piano-take/1` take file. The score is saved once in `reports/scores/`,
   so a report replays as it is: the command is in the file, for example
   `piano check scores/3a3f9c2ce113beca.musicxml '5-8' 'take-12-default-20261210-101500.txt' --tempo 100 --hands both`
   from the reports folder. `piano check` knows nothing of wait mode or
   other thresholds; the file says when that matters, and `piano replay`
   re-evaluates the saved take as it was. Any command that reads a take file reads a
   report.

**Profiles** let several people practise on one computer. The button with
the open profile's name, beside the gear on the pieces screen, opens them:
tap a name to switch, **+ New profile** to make one with nothing added yet,
or rename the open one. Each profile has the pieces it added, with their
segments and variants, and its own takes, grades and reviews. With more
than one profile, the app opens by asking who is practising, the profile
used last in focus (Enter takes it, the arrows move between the names);
with only one, it opens that one. A take must end before the profile can
change.

**Settings** holds what is set once: the MIDI input, the click sound and
where the clicks go, and the computer keyboard. When something there would
stop a take (no piano found, several inputs and none chosen), the panel
says so beside a button that opens it.

**Without a piano**, turn on *Computer keyboard instead of the piano* in
Settings. A full piano appears along the bottom of the window,
playable at any time by touch (several fingers at once, sliding from key
to key), with the mouse or with the computer keyboard. The keys
the computer keyboard reaches are tinted and carry their letter, by place
on the keyboard whatever its layout: the bottom letter row is the white
keys from C (Z/W, X, C…) with the row above as black keys, and the top
letter row continues an octave higher with the number row as black keys.
They start on the segment's lowest C; ←/→, or the ‹ › buttons above the
piano, move them by an octave. Notes
sound in the window itself, without the delay of a MIDI software synth.
During a take they are also recorded, and the count-in clicks sound too;
choose an output under *Clicks to* to hear a take on a MIDI device (such
as the piano) instead. Such takes are saved with source `keyboard`.

The app uses the same event logs as the CLI, so segments defined with
`piano segment add` (with `--profile` for another profile than the first)
appear in the app. `PIANO_DB` overrides them with one log, and then there
are no other profiles.

`npm run dev` without Tauri serves the window in a browser with a stand-in
backend made from real takes (`test/fixtures.json`), for trying the
interface without a piano; what it keeps lasts until the tab is closed.
`npm test` checks that every note of every included score is found on
Verovio's engraving and that slips are placed correctly; `npm run e2e`
drives the window in Chromium with Playwright (`e2e/`), starting
`npm run dev` itself if it is not running (`npx playwright install
chromium` first, once). The fixtures are written by the `practice` crate's
tests, which fail when they are out of date; rewrite them with
`UPDATE_FIXTURES=1 cargo test -p practice --test ui_fixtures`.

Every push and pull request runs the same checks on GitHub Actions
(`.github/workflows/ci.yml`): `cargo fmt`, `clippy` and the tests, the
repertoire's build check, the desktop crate with its window embedded, and
the window's type check, unit tests and end-to-end tests.

## Start with the included pieces

Fourteen tunes in simple arrangements (at level 1: Ode to Joy, Lightly Row,
When the Saints and others; at level 2: Twinkle, Twinkle, Frère Jacques as a
round, Oh! Susanna and others), six Christmas carols (levels 1 to 3: Deck
the Halls, Good King Wenceslas, We Wish You a Merry Christmas, O Christmas
Tree, Silent Night and Joy to the World), sixteen pieces from Schumann's
Album for the Young op. 68 (nos. 1–14, 16 and 18, levels 2 to 4) and the
first seven pieces of Bartók's For Children, book 1, transcribed from the
1909 edition (levels 2 and 3), come with practice segments already defined.
`piano repertoire list --tag christmas` lists the carols with Jingle Bells
and Schumann's Knecht Ruprecht:

```bash
piano repertoire list
piano repertoire list --level 2 --tag folk-song --sort tempo
piano repertoire show schumann-op68-1  # its segments; --musicxml FILE writes the score
piano repertoire add schumann-op68-1
piano record 1 --cold --label         # count-in, play, then answer two questions
```

Every piece has a level and tags: what it is (folk song, character piece)
and what it teaches (five-finger position, left-hand melody), and what its
score holds (chords, staccato, repeats, a pickup). `piano repertoire tags`
lists them. `list` filters by `--level 2` or `--level 2-3`, `--tag` (repeat
it to need several), `--search` and `--added`/`--new`, and sorts by level,
title, composer, tempo or length; `add --all` takes the same filters. In the
desktop app the same search sits above the pieces, with the level, tag and
order controls behind **Filters** as rows of buttons (the button counts
the filters that are on); tap a tag to show the pieces that carry it.

Each segment also gets its hand and tempo variants, numbered after all the
segments; `piano segment list` shows them with their hands and tempo, and
`piano record` takes their ids like any other segment's. `piano segment add`
defines them too, and logs made before variants existed get them when the
desktop app starts.

See [repertoire/README.md](repertoire/README.md) for the sources, licences
and what the practice editions leave out.

## Auto schedule

Auto schedule practises only the pieces you mark **Active** (new segments
are started, learnt ones reviewed) or **Maintaining** (reviews only). A
piece is **Paused** (Free play only) until you say otherwise: set it on
the piece's card or above its score in Free play, on the Auto-schedule
home, or with `piano piece status schumann-op68-18 active`.

The home screen asks how long you have (10, 15, 20 or 30 minutes) and
shows the repertoire's health (learning, solid, needs refresh) and your
minutes this week; there are no streaks and no overdue counts. **Start
session** hands over to the planner: each step opens on the score with
why it was chosen now, the time left above it and the takes so far.

- A **cold review** is one unguided pass, no metronome. A **new segment**
  starts with a cold probe at both hands, full tempo; if it goes well it
  is learnt already. **Start on ladder** skips the probe.
- **Learning** and **repair** steps run short mini-blocks on the ladder
  (right hand, left hand, both hands, at 60, 80 and 100 %), with the
  metronome on. **Step down**, **Step up** or a step of the ladder change
  it for the block.
- **Wait mode** is switched on when the planner suggests it (a 60 % take
  that fell apart); a completed wait-mode pass brings back the timed 60 %
  step. Metronome and wait mode can be switched, except that a cold
  review never offers the metronome (it would no longer be cold).
- **Next item** skips the item for the rest of the practice day (until
  4 a.m.), in every session that day. The **target tempo** `−`/`+` and
  **Archive segment** re-plan at once.
- After each take its report shows; **Continue** goes on to what the
  planner picks next, from the log as it now is. If the grade is wrong,
  correct it in the report first: your grade, not the evaluator's, drives
  the schedule.
- The session ends with an optional **play-through** (a warm, graded take
  with its report) or **Finish now**. If it runs out of things to do with
  time left it says *All caught up for today* and offers extras (a
  play-through, more warm practice, one more new segment), which start
  only if you pick one.

From the command line:

```bash
piano status                     # health, minutes this week, pieces, where each item stands
piano status --all --json        # paused pieces' items too, as JSON
piano plan --minutes 20          # what a 20-minute session would pick, and why
piano piece status <piece> maintaining   # active, maintaining or paused; without one, shows it
```

`piano plan` imagines every take going well and writes nothing: a real
session re-plans after every take.

## Use

```bash
piano import piece.musicxml              # also .mxl; prints bars, tempo, unsupported notation
piano bars piece.musicxml                # unfolded bar order with repeat passes
piano segment add piece.musicxml 5-8 --name "B section" --tempo 92
piano ports                              # list MIDI inputs and outputs
piano record 1 --cold                    # count-in, play; ends after the last bar (or Enter)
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
- **A segment is identified by its bars**, not by its name or tempo, so
  those can change without touching its takes:
  `piano segment rename 3 "B section"`, `piano segment tempo 3 96`.
  Its variants follow. `piano segment archive 3` stops offering a segment
  and its variants (`segment list --all` still shows them, and their takes
  stay), and `piano segment restore 3`, or adding the same bars again,
  brings it back. Adding the same bars again with `--name` or `--tempo`
  sets those. Pass `--tempo` to `record` or `grade` to practise one take
  at another tempo.
- **Repertoire updates**: when a later version of the app gives a
  repertoire segment another name or its piece another tempo, the desktop
  app (and `piano repertoire add` again) takes it, unless you set that
  name or tempo yourself.
- **The log** lives in the platform data directory (for example
  `%APPDATA%\piano-practice\piano.sqlite3` on Windows). Override it with
  `--db PATH` or `PIANO_DB`.
- **Profiles**: each player on the computer has a log of their own, so
  their pieces, segments, takes and reviews (and `piano validate`) stay
  apart. The first profile is `piano.sqlite3`; the others are in
  `profiles/` beside it. `piano profile list` shows them, `piano profile
  add Anna` makes one and `piano profile rename Default Tim` renames one.
  Pass `--profile Anna` (or set `PIANO_PROFILE`) to any command to use it;
  without it, commands use the first profile. `--db` and `PIANO_DB` name
  a log directly instead, and `PIANO_DATA_DIR` moves the profiles to
  another directory.
- **Cold attempts**: `--cold` marks a take as a cold review. It counts only if
  it is graded, played without a metronome, and its bars were not already
  played in those hands earlier that practice day (days roll over at
  4 a.m.): the right hand alone leaves the left hand cold, and pass 1 of a
  repeat warms up pass 2. "Earlier" goes by when takes were recorded, not
  by when they reached the log.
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
Segment 2: The Reaper's Song, Album for the Young op. 68 no. 18, bars 5–8, first time
6/8 at 100 quarter notes per minute; count-in: one bar (6 beats)
First notes at bar 5 beat 1 (pass 1): RH D4 B4 · LH G3
Recording starts now. It ends one beat after the last bar; press Enter to end it sooner, or stop playing for 4 s.
  1 2 3 4 5 6  play!
End of the segment.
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
- `--metronome` keeps clicking while you play, each bar in its own time
  signature and following the score's tempo markings inside the segment
  (the target tempo holds where the segment starts). That is guidance, so
  the take is not a cold review.
- `--wait` records in wait mode: each onset's keys are named and awaited
  in turn, untimed, wrong keys are told, and the take ends after the last
  one. It is saved ungraded and is not a cold review.
- If the piano echoes the clicks back, they are left out of the take.
- The take ends one beat after the segment's last bar at the target tempo,
  timed from the beat after the count-in (with no count-in, from your first
  note). `--keep-recording` records past it, until Enter, `--seconds` or
  the silence timeout.

### Without a piano: the computer keyboard

`piano record 1 --keyboard` turns the computer keyboard into a small piano,
to try the whole loop without MIDI. It also works in builds without the
`live` feature.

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
- Enter or Esc ends the take, as do the end of the segment and the silence
  timeout; Ctrl+C cancels it.
- Every note has velocity 80. With a MIDI output (`--click-port`, or the
  only one there is, such as Microsoft GS Wavetable Synth on Windows), you
  hear your notes and the count-in.
- Note lengths need key releases. Windows reports them; elsewhere only
  terminals with the kitty keyboard protocol do (kitty, WezTerm, foot,
  Ghostty, Alacritty, recent iTerm2). In other terminals every note lasts
  250 ms and the pedal toggles.
- Takes are saved with source `keyboard`. To keep them out of your real
  log, pass `--db scratch.sqlite3`.

## What the report contains

- wrong, missed and extra notes, with bar, beat, pass and hand
- hesitations (gaps longer than written at the local tempo, rests included),
  stops and restarts
- tempo while playing and with pauses, against the target
- timing unevenness: how far each onset falls from a steady pulse fitted on
  its neighbours, on average and at its worst, against the average Easy
  allows (6% of a quarter note). The desktop app draws it under the findings: the
  local tempo along the take against the target, and each onset's offset
  from the pulse. Tap a dot, or "Most uneven", to find the note on the score.
- hand synchrony, chord spread
- note lengths, velocity per hand, staccato held too long, pedal (CC 64)
- the grade (Again, Hard, Good, Easy) with its reasons, or why the take is
  ungraded (a capture failure such as a disconnect, or no notes)

## Layout

```
crates/score    MusicXML import, note and occurrence IDs, hands, repeats, segments
crates/midi_io  timestamped takes, take files, live capture (midir)
crates/eval     alignment, metrics, rating
crates/store    append-only SQLite event log: pieces, items and their settings, takes
crates/practice the loop both apps share: cue, capture, saving and labelling takes
crates/learner  learning state rebuilt from the log: FSRS, the ladder, health
crates/planner  time-budgeted Auto-schedule sessions: what to play next, and why
crates/schedule Auto schedule for the apps: the session wrapper, day skips, status, plan
apps/cli        the `piano` binary
apps/desktop    the desktop app: Tauri 2, TypeScript, Verovio 6.4.1 (bundled)
corpus/         replay corpus: scores, takes, annotated cases
repertoire/     starter pieces: Mutopia sources, MusicXML, segments, build.py
```

The window's TypeScript types are generated from the Rust ones; rewrite
them with `UPDATE_BINDINGS=1 cargo test -p schedule --test bindings`.

MusicXML is read with `roxmltree` instead of the `musicxml` crate named in the
design. A small reader of our own makes it easier to report exactly which
notation the levels 1–3 evaluator does not handle.

## Validating milestone 1

Milestone 1 was done when grading from MIDI agreed with the player's own
judgement, and that validation is complete. While it ran, the desktop app
saved every report left alone as agreeing with the evaluator; it no longer
does, so everyday takes add no validation data. Corrections made in a
report are still saved, and still count in `piano validate`. The rest of
this section describes the checks, which remain useful after a change to
the evaluator.

How the takes were reviewed:

1. Record takes in the desktop app. The report appears straight after each
   take.
2. When something in the report is wrong, correct it there. Each change is
   saved at once.
   - **Report**, then pick the grade you would give.
   - **✗** beside a finding means it was not a mistake.
   - **Missed a slip?** Choose what happened, then tap the note, or the bar,
     on the score.
3. Run `piano validate` from the repository.

Reviews go into the event log, and every fourth reviewed take is held out
for the final check automatically. You can reopen an older take from the
list and correct it the same way.

The CLI still has the older, blind flow. **`--label`** on `record` or
`grade` asks for your grade and the slips you noticed before the report:
`5 wrong`, `6:1 hes`, `5.2 missed` (bar 5 on its second pass). Those
labels count too, unless the take also has a review.

**`piano validate`** prints one summary:

- the controlled corpus (`corpus/`, 33 hand-written synthetic cases)
- the synthetic sweep: every repertoire segment played with random slips
  under steady and human timing, which must find 98% of the slips with at
  most 0.05 false alarms per take (`piano sweep` shows the failing takes,
  each with the commands that reproduce it)
- the replay of every stored take, which must reproduce its stored
  evaluation exactly
- the grade rules: every stored grade must follow from its evaluation's
  findings and metrics
- agreement on the tuning takes, each figure against its acceptance
  threshold:
  - grades that match yours, for information only: milestone 1 checks
    that grades follow the rules, and milestone 4 judges the rules by how
    well grades predict later attempts;
  - your slips that were found (the findings you kept, plus the ones you
    added);
  - false alarms per take (findings you marked as not a mistake, or that are
    not among your slips)
- every take where you and the evaluator differ, and what to do next

Try other grading thresholds on the tuning takes with
`piano validate --thresholds t.json`; the synthetic sweep grades with them
too (`piano sweep --thresholds t.json` on its own). When the tuning takes pass and at
least 3 takes are held out, run `piano validate --final` once. It opens the
held-out takes and gives the verdict for moving on to scheduling. Every run
is recorded, and a later final check says it is no longer blind.

The default acceptance thresholds: at least 8 tuning and 3 held-out takes,
85% of your slips found, and at most 0.5 false alarms
per take. Change them with `--acceptance a.json` (fields
`min_tuning_takes`, `min_held_out_takes`, `event_recall`,
`unnoted_findings_per_take`, `beat_tolerance`), but before the final check.

`cargo test` runs the unit tests, the corpus and the replay checks end to
end. See [corpus/README.md](corpus/README.md) for the controlled case
format.
