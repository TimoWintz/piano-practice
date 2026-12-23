# Piano practice app — design notes

Nov 29, 2026 · @Timothée Wintz

## Vision and scope

A native piano practice app that decides what to practise each day with an Anki-style memory model, instead of fixed lessons. It grades recorded performances from MIDI, or from a microphone, and keeps working when practice is irregular.

| Decision | Choice |
| --- | --- |
| Learners | Adults, late beginner to early intermediate; basic notation reading assumed |
| First user | The author, a late beginner who can play some pieces with effort |
| Level ceiling | One level above the first user's current "not yet"; it rises with them |
| Input | MIDI (digital piano over USB); a microphone for a piano without it, which hears notes and when they start, nothing more |
| Display | Notation only; no falling notes, no keyboard view |
| Platforms | Windows first, Android later |
| Licence | Personal, open source; content public domain or openly licensed |
| Language | Rust throughout |
| Irregular practice | No visible backlog; every session is sized to the time available |

Repertoire mode comes first because it is what the first user needs daily. The beginner skill graph with generated exercises follows, for other learners.

## Research basis

The evidence for interleaving and for keeping success rates high is firmer than the evidence for spacing. Most studies are small (10 to 100 participants), so the app should test its own scheduling policies on its users' data.

| Finding | Evidence | Design consequence |
| --- | --- | --- |
| Interleaving beats blocked practice at retention, and learners misjudge it | [Abushanab & Bishara 2013](https://pubmed.ncbi.nlm.nih.gov/23508339/): 25 trained pianists were faster with blocked melodies during practice but faster with random-order ones 2 days later. [Carter & Grahn 2016](https://www.ncbi.nlm.nih.gov/pmc/articles/PMC4989027/): interleaved pieces rated better whenever ratings differed | The app chooses the order and grades the take; the player only corrects a grade they see is wrong; the app explains why it switches |
| Spacing is less established for motor skills | [2017 piano study](https://pmc.ncbi.nlm.nih.gov/articles/PMC5553926): no spacing effect with lags of 15 minutes or less; the authors call for longer lags | Spacing across days is treated as a hypothesis, tested within each user |
| Sleep consolidates, and similar new material can interfere | [Duke & Davis 2006](https://www.bohrium.com/paper-details/procedural-memory-consolidation-in-the-performance-of-brief-keyboard-sequences/811914798185840641-5172): overnight gains; learning a second sequence on day 2 inhibited consolidation of the first | Cap similar new material per day (a hypothesis) |
| Quality of practice matters more than quantity | Duke, Simmons & Cash 2009 ([summary](https://musicmark.org.uk/news/8-things-top-practicers-do-differently)): incorrect trials hurt, the proportion of correct trials helped; top players located errors, varied tempo, repeated until stable | The tempo controller keeps success high; items graduate only when stable |
| Optimal difficulty depends on skill level | Guadagnoli & Lee 2004, challenge point framework | Tempo is the difficulty knob; interleaving ramps from blocked to random as an item matures |
| Heavy real-time guidance helps practice but can hurt retention | Guidance hypothesis (Winstein et al. 1994) | Wait mode only during acquisition; cold attempts without guidance |
| Autonomy, positive expectancies and an external focus help learning | [OPTIMAL theory](https://pubmed.ncbi.nlm.nih.gov/26833314/); [feedback after good trials](https://informahealthcare.com/doi/abs/10.1080/02701367.2007.10599402) (mixed evidence); [frequent external-focus feedback](https://www.frontiersin.org/articles/10.3389/fpsyg.2010.00190/full) | Real choices for the learner; feedback opens with what improved and talks about the sound, not the fingers |
| Skilled readers look further ahead, and adjust how far | [Eye-hand span study](https://www.tandfonline.com/doi/abs/10.1080/713756756): a little over one beat on single-line melodies, larger for skilled readers; [Lim et al. 2019](https://www.nature.com/articles/s41598-019-54364-y) | Look-ahead training by masking played notes (untested as a training method) |
| Reviews of advanced material can credit prerequisites | Math Academy's FIRe model of hierarchical spaced repetition | Fractional credit flows down the skill graph |

## Core learning model

Every unit of practice is an item with its own memory state. An item stays in acquisition until it is stable, then moves to retention, where the first cold attempt of the day counts as the review.

Items form a hierarchy in the event log. A hand or tempo variant points at its segment, and a seam or chain lists the items it builds on as prerequisites. What defines an item is fixed: its type, its score revision and bars, its hands and tempo share. Its name, target tempo and whether it is archived are settings that the player, or a repertoire update, can change later without touching its takes.

### Item types

| Item | What it is | Scheduling |
| --- | --- | --- |
| Segment | A phrase of 2 to 8 bars of a piece | Acquisition, then retention |
| Seam | The join between two segments, where pieces usually break | Acquisition, then retention |
| Chain | A section or the whole piece, unlocked once its parts are stable | Retention |
| Technique | A scale, arpeggio or cadence in one key and hand configuration | Retention, keys interleaved at random |
| Skill node | A beginner skill practised through generated exercises | Acquisition, then retention |
| Reading drill | A note, interval or chord shape shown; the learner plays it | Classic spaced repetition on correctness and response time |
| Sight-reading | New material every time | Not spaced: adaptive level only |

### Two modes

The desktop app has two top-level modes backed by one shared event log:

- **Auto schedule** (default landing screen). The learner picks a time budget and lets the planner choose what to practise next, with repertoire health and weekly minutes shown instead of streaks or overdue counts.
- **Free play**. The pieces library and segment practice view, where any piece, segment, or hand/tempo variant can be opened and played freely.

Takes recorded in Free play still feed the shared event log: they count as cold reviews when eligible, warm up bars for the day, advance or move the acquisition ladder, and record indirect credit.

Each piece in the library has a practice status — **Active** (learning new segments and reviewing graduated ones), **Maintaining** (reviews only, no new segments), or **Paused** (free-play only). Newly added pieces (and pieces from pre-milestone-2 logs) default to **Paused**, so browsing or trying pieces in Free play never floods Auto schedule.

### Two regimes

- **Acquisition.** The app sets the tempo and guidance to keep the success rate in a target band. Metronome guidance is never switched on by the app: it starts off at every step, and the player can switch it on (except on cold reviews, which never offer it). Basic wait mode is available during acquisition. An item acquired via the ladder graduates after clean (`Good` or `Easy`), unguided takes at target tempo on at least two different days. FSRS learns only from cold reviews: if the graduating take was a cold review, FSRS is initialised from it; if it was warm, the item enters retention without a memory state, awaiting its first cold review, which falls due the next practice day and initialises FSRS (an `Again` there counts as a lapse).
- **Retention.** The item has an FSRS memory state, rebuilt deterministically from the event log. A cold review is a direct, unguided attempt in keep-going mode, with feedback afterwards. The player must be playing that material for the first time that day. Material is a written bar in one hand: after the right hand alone, the left hand of the same bars is still cold. The passes of a repeat play the same written bars, so they count as the same material. For example, after playing bars 5–8 in a whole piece, an isolated take of bars 5–8 counts as practice. Schedule the cold review before any overlapping warm-up. If a segment and its chain are both due, choose one for the cold review. Later takes can still guide the acquisition loop.

### Hand and tempo variants

Each segment comes in nine variants: both hands, the right hand alone and the left hand alone, each at 60 %, 80 % and 100 % of the target tempo. A one-hand variant expects only that hand's notes, and the other hand's notes count as extra. Each variant keeps its own takes. A one-hand variant is left out when that hand has nothing to play in the bars.

The variants are steps of one ladder, worked through one at a time. The planner proposes only the current step and never offers all nine together.

1. Right hand at 60 %, then left hand at 60 %.
2. Right hand at 80 %, then left hand at 80 %.
3. Both hands at 60 %, then 80 %, then 100 %, which is the segment itself.

Hands-separate at 100 % is optional. It is offered only to repair a hand that keeps failing.

- **Starting a new segment.** Auto schedule starts a brand-new segment with a cold probe at both hands 100 %, alongside a quick button to jump straight onto the ladder. If the cold probe is `Good` or `Easy`, the segment enters Retention immediately (initializing FSRS from that cold review). If it is `Hard` or `Again` (or the learner skips straight to the ladder), it enters Acquisition at the ladder step pointed to by the findings (or at the bottom when skipped).
- **Moving up, staying, moving down.** A take graded `Good` or `Easy` moves up one step. `Hard` stays on the current step. `Again` drops back one step, or to the failing hand's step when findings sit in one hand. At a 60 % step there is nowhere useful to drop to: the step stays (both hands at 60 % does not go back to a hand alone at 80 %), and wait mode is suggested.
- **Basic wait mode.** Wait mode (`guidance = 'wait'`) highlights the next expected onset/chord on the score, flashes wrong pitches red without failing the take, advances once all pitches of the onset are played, and logs completion as an ungraded take. It is available as a toggle on any acquisition step and in Free play; Auto schedule suggests it when a 60 % timed take gets `Again`, but never switches it on: the player does. Completing it moves back to timed 60 %.
- **Retention.** Only the segment itself, both hands at 100 %, graduates and gets an FSRS memory state. The other variants are acquisition aids, with a history of their own but no schedule.
- **Lapses.** An `Again` on a Retention cold review updates FSRS normally (recording the lapse and shortening the next interval) and immediately offers an in-session repair mini-block starting at the ladder step its findings point to, never at the bottom unless needed. Tomorrow's cold review tests whether the repair stuck.

In Free play, every variant can still be picked by hand. Predefined repertoire segment splits stay as-is for Milestone 2, with archiving a segment and adjusting its target tempo as stopgaps; the `all` ("whole piece") item is treated as a `Chain` whose prerequisites are the piece's non-archived phrase segments, unlocked for Auto schedule once all of them graduate (always playable in Free play). Seams and visual custom segment editing wait for Milestone 3.

### Grading from MIDI

Each attempt is aligned to the score, then measured:

- wrong, missed and extra notes
- timing residuals around the player's local tempo, with achieved tempo reported separately against the target
- hesitations, from gaps longer than the written interval (including rests) at the surrounding tempo. Estimate that tempo from neighbouring onsets, excluding the gap being tested and neighbouring gaps that are themselves hesitations or stops, so pauses close together do not hide each other
- synchrony between the hands
- legato and staccato, from note-off times
- evenness, from velocity; voicing at intermediate level
- pedal, from MIDI controller 64

### Mapping a cold attempt to an FSRS rating

First check that the MIDI capture is usable. A device disconnect can look like a player stopping. Mark a known capture failure as ungraded, retain the events and record any passage already played as an exposure. Only a valid cold review updates FSRS.

Define the minimum passing performance for the segment before the take. It requires a complete, continuous play-through within agreed limits for pitch errors, hesitations and minimum tempo. The minimum tempo can be lower than the target. Award the highest rating whose criteria are met. FSRS interprets Hard as successful recall with difficulty. [Anki manual](https://docs.ankiweb.net/deck-options.html#fsrs)

The player sees the grade in the report and can correct it. A corrected grade overrides the evaluator's for scheduling: FSRS, ladder moves, graduation, lapses and repair all use the player's grade, and the planner records a session's take once its report is left, so a correction made there counts. The evaluator's grade and the correction are both kept, so the two can still be compared.

| Rating | Cold attempt |
| --- | --- |
| Again | Stopped, restarted, or completed the passage below the passing standard |
| Hard | Met the passing standard, with errors, hesitation or a tempo below target |
| Good | Clean at target tempo or faster |
| Easy | Clean, above target tempo, with even timing |

Store the raw metrics alongside each rating so the thresholds can be recalibrated from the learner's own data and the history recomputed.

## Scheduling and irregular practice

The planner fills the time the learner has today, and nothing is ever shown as overdue. Retrievability is a continuous function of elapsed time, so a gap of any length is handled the same way.

- **Time budget, not a due list.** The learner picks a budget (for example 10, 15, 20 or 30 minutes). Rather than locking a fixed queue up front, the planner picks the next item dynamically from the remaining time by expected benefit per minute, under interleaving constraints and a cap on new material (e.g. 1–2 new segments entering acquisition per day, introduced in score order from the currently open Active piece first; clean `Good`/`Easy` cold probes enter retention directly without burning the daily cap, and a new Active piece opens only once open pieces have no unseen segments or unfinished acquisition work left for today).
- **Priority from model state, not due date.** Priority combines retrievability, the expected stability gain and the learner's goals, such as a recital date. In Anki's backlog simulations, sorting by due date was one of the worst orders.
- **Implicit credit.** Log which passages the player actually reached in a seam, chain or tune, including an end-of-session play-through. Those exposures determine which later attempts can count as cold. In the planner, recent indirect credit (for example, a clean whole-piece `all` chain review) discounts priority for covered component segments without mutating their direct FSRS review history.
- **Re-entry after a break.** Continuous FSRS retrievability handles gaps naturally in Milestone 2. Later, a 3 to 5 minute diagnostic of cold plays near the edge of competence can update the model after long breaks, followed by a short consolidation phase before new material; beginners step back down the skill graph rather than resume where they stopped.
- **No streaks.** Progress shows as repertoire health and weekly minutes, so a missed week does not read as failure.
- **Transparent choices and escape hatches.** Each item shows why it was chosen now. Inside a session, the learner can skip an item for today (`Next item`), step up/down or pick a variant manually during an acquisition block, adjust the segment's target tempo inline, or archive an awkward segment. The planner keeps no state between sessions, so the day's skips are kept with the profile (outside the event log) and apply to every session that practice day. A session that runs out of material with time left says so and offers optional extras (a play-through, more warm practice, one more new segment); none starts on its own. Later, the learner also sees their own retention for interleaved versus blocked passages.
- **N-of-1 experiments.** Some schedule choices are randomised within the user: interleaved versus blocked, short versus long spacing. A hierarchical model pools information across items and pieces.

### Session shape

1. **Stable opener.** Start with one high-retrievability Retention item (a valid cold review, scheduled before any overlapping warm-up).
2. **Dynamic interleaved core.** Mix due Retention reviews and Acquisition / repair mini-blocks until the last few minutes of the budget. Cold reviews take a single pass (plus an in-session repair mini-block if lapsed). Acquisition items run short adaptive mini-blocks (for example up to 3–4 takes, one ladder step advance, or two consecutive `Again`s) before rotating to another segment or piece.
3. **Optional play-through closer.** End with a play-through of a graduated or favourite piece. It shows the normal report and is saved as a `practice` take (not cold), so its bars are logged as exposed and cannot be re-graded as cold later that day.

## Content

Content comes from two places: exercises generated from a skill graph, and public-domain repertoire transcribed into MusicXML. The project publishes its own transcriptions and arrangements under CC0.

### Skill graph and generators

- Each node is an atomic skill with prerequisites, a mastery criterion and an exercise generator. Generated variants keep exercises from being memorised.
- The graph is hand-built for the beginner stage, roughly 50 to 100 nodes. Above that, pieces become the primary items, and technique families (Alberti bass, octaves, pedalling, ornaments) are tagged automatically from each piece's MusicXML.
- A piece is a goal node. The home screen shows pieces within reach, such as "2 skills from Diabelli No. 1".
- An arranger takes a public-domain melody, transposes it into a known hand position, simplifies the rhythm and adds a left-hand pattern the learner already knows.

### Public-domain repertoire

| Collection | Why it fits | Source |
| --- | --- | --- |
| Diabelli, Melodious Exercises op. 149 | 28 duets; the primo stays in fixed five-finger positions, and the app plays the secondo | [IMSLP](<https://imslp.org/wiki/28_Melodische_%C3%9Cbungsst%C3%BCcke,_Op.149_(Diabelli,_Anton)>) |
| Beyer, Vorschule im Klavierspiel op. 101 | 106 progressive exercises; early numbers have a teacher accompaniment | [IMSLP](<https://imslp.org/wiki/Vorschule_im_Klavierspiel%2C_Op.101_(Beyer%2C_Ferdinand)>) |
| Türk, Handstücke für angehende Klavierspieler | 120 short pieces for beginners, 1792 and 1795 | [IMSLP](<https://imslp.org/wiki/120_Handst%C3%BCcke_f%C3%BCr_angehende_Klavierspieler_(T%C3%BCrk,_Daniel_Gottlob)>) |
| Next stage | Anna Magdalena Notebook, Leopold Mozart's Notebook for Nannerl, Gurlitt, Czerny, Köhler, Le Couppey, Schumann op. 68, Burgmüller op. 100 | IMSLP, Mutopia |
| Bartók, For Children | Original 1908–1910 edition only; the 1945 revision is still under copyright | IMSLP |
| Folk tunes | Melodies are public domain; the project writes its own arrangements | Own work |

### Score sources

| Source | Format | Licence | Caveat |
| --- | --- | --- | --- |
| [Mutopia](https://www.mutopiaproject.org) | LilyPond, MIDI, PDF | CC BY-SA, CC BY or public domain, per piece | LilyPond to MusicXML is lossy |
| [OpenScore](https://creativecommons.org/2017/06/30/openscores-plans-liberate-sheet-music/) | MuseScore, MusicXML | CC0 | Collections focus on larger repertoire |
| [IMSLP](https://imslp.org/wiki/IMSLP%3ACopyright_Made_Simple) | Mostly PDF scans, some MusicXML | Public domain, by edition | Use old editions; EU editions can be protected up to 30 years, IMSLP applies 25 |
| [Learning the Code](<https://s10.imslp.org/wiki/Learning_the_Code_(King%2C_James_L.)>) | PDF | CC BY-SA 4.0 | A complete beginner method |
| PianoBooster course | MIDI | Creative Commons | Made for PianoBooster |

The first 40 pieces will be transcribed from 19th-century scans, by hand in MuseScore or with Audiveris optical music recognition plus corrections. Each gets hand assignments and fingering. The licensing rules here follow IMSLP and Mutopia practice; they are not legal advice.

## Level ladder

The first user sits around level 2 to 3, so v0.1 covers levels 1 to 3. The ceiling is one level above the first user's current "not yet", and the evaluator gains each level's capabilities just before they are needed.

| Level | Benchmark pieces | What is new | What the evaluator must handle |
| --- | --- | --- | --- |
| 1 | Türk Handstücke (easy numbers), Diabelli op. 149 primo | Five-finger positions | One voice per hand; simple alignment |
| 2 | Minuet in G (Anna Magdalena Notebook), Schumann op. 68 no. 1–2 | Position shifts, two independent lines | As level 1, plus position shifts |
| 3 | Burgmüller op. 100 (La candeur, Arabesque), Clementi Sonatina op. 36 no. 1 | Chords, Alberti bass, articulation, dynamics, faster tempos | Chord-aware alignment; loudness per voice |
| 4 | Bach Little Preludes, Tchaikovsky op. 39 | Two voices in one hand, pedal | Polyphonic alignment, pedal analysis |
| 5 | Bach Two-Part Inventions, Chopin Prelude op. 28 no. 4, Waltz in A minor (posth.) | Ornaments, rubato, full polyphony | Everything, including telling rubato from timing errors |

- **Fingering is invisible to MIDI.** The score shows fingering. For pieces without any, a fingering is suggested with the HMM models of [Nakamura et al.](https://statpianofingering.github.io/demo.html), trained on the PIG dataset.
- **Difficulty ordering** relies on the skill-graph tags. Published difficulty models are coarse: the best [CIPI](https://zenodo.org/records/8037327) model reached 39.5% balanced accuracy across 9 levels.

## Technical architecture

Everything is written in Rust, and an existing crate covers every part except the aligner. The score model assigns each written note a stable ID within an immutable score revision. Unfolding repeats gives each visit to that note its own occurrence ID. The aligner and event log refer to occurrences, so a missed note on the second pass can be traced to that pass. A note's ID is the index of its `<note>` element in the file, counting the grace and cue notes the reader skips, so reading more notation later does not renumber the rest. Ties are followed per occurrence, since a written note can continue a tie on one pass and be struck on another. The desktop renderer maps the written note ID to its SVG element in Verovio.

The player plays one part: the part named *primo* in a duet, or else the first. Other parts, such as a duet's secondo or a teacher's accompaniment, are drawn greyed and never expected. The upper staff of a two-staff part is the right hand. A one-staff part is the left hand where it is in bass clef.

| Part | Crate | Note |
| --- | --- | --- |
| MIDI in/out | `midir` | Use the callback's timestamps, not the system clock; Android through AMidi (API 29 and later) |
| Score reading | [`musicxml`](https://docs.rs/musicxml/latest/) | Reads `.musicxml` and compressed `.mxl` |
| Notation rendering | [`verovio`](https://docs.rs/crate/verovio/0.3.4/source/README.md) | Young third-party binding (0.3.x); fallback is Verovio's JavaScript toolkit in the webview |
| Scheduling | [`fsrs`](https://docs.rs/fsrs/6.6.2) | FSRS 6.6.2, as used by Anki, with the parameter optimizer |
| Accompaniment sound | [`rustysynth`](https://github.com/sinshu/rustysynth) | Pure-Rust SoundFont synthesizer; MIDI out to the piano comes first |
| Event log | `rusqlite` | Readable from R with DBI/RSQLite |
| Interface | Tauri 2 | After the command-line milestone |

### Cargo workspace

```
piano/
  crates/
    domain/   # value types the log, learner and planner share
    score/    # MusicXML import, note IDs, hands, segments, unfolded repeats
    midi_io/  # timestamped MIDI input/output (midir)
    hearing/  # notes from the sound of a piano (Basic Pitch), microphones (cpal)
    eval/     # alignment, metrics, rating mapping
    learner/  # fsrs wrapper, acquisition controller (tempo ladder)
    planner/  # session for a time budget, interleaving constraints
    schedule/ # the apps' side of Auto schedule: session wrapper, day skips, status
    store/    # append-only SQLite event log, state recomputation
  apps/
    cli/      # milestone 1
    desktop/  # Tauri, later
```

### Microphone

A microphone take becomes a take like any other before it is evaluated: note-ons at a constant velocity, from a device whose name starts with `Microphone: `, saved with source `microphone`. The evaluator is the same, except that it reports no velocities for such a take; note lengths and the pedal are absent because the take holds no note-offs.

- **The model** is Spotify's [Basic Pitch](https://github.com/spotify/basic-pitch) (Apache-2.0, 36,000 weights), run by a small engine of our own in `crates/hearing`; a test holds it to the original's output. It runs on the computer, and the sound is neither saved nor sent anywhere.
- **Two hearings.** During the take each note is judged about 0.2 s after it is struck, which is enough to follow the player and for wait mode. When the take ends the whole sound is judged again, with what came after each note, and that is what is graded.
- **The score helps decide.** A written note, at the time it is due, needs little evidence to count; a note that is not written needs a lot. A note that may be only the overtones of a lower one gets the benefit of the doubt. The errors this leaves are mostly slips an octave from a note played with them, and notes in dense chords.
- **Clicks** come from the computer at 6.5 and 8 kHz, above what the model is given to hear, so that they are not taken for notes.
- **Only the notes heard are kept**, so `replay` evaluates them again but does not listen again. The CLI reads WAV recordings to try the listening itself.

### Aligner

- **Levels 1 to 3.** Start with measured MusicXML passages containing one voice per hand, written rests, block chords and simple repeats. Report unsupported notation when importing a segment. Align the written onsets to the played notes by dynamic programming, using pitch sets and the expected interval at the player's tempo. Allow the notes of a written chord to arrive slightly apart. Preserve separate attacks when the score calls for two fast notes in succession. Keep the original MIDI timestamps for measuring hand synchrony and hesitations.
- **Level 4 and above.** Link [Nakamura's alignment tool](https://midialignment.github.io/demo.html) (C++, MIT licence) through FFI. It plugs in behind the evaluator's `Aligner` trait, which yields a note-to-note alignment; findings, metrics and grades are computed from that alone. [Parangonar](https://pypi.org/project/parangonar) is the Python reference to compare against.
- **Repeats** are unfolded at import. Segments are scored separately, which avoids the failures symbolic aligners show on scores with repeats.

### Event log

Keep the original score revision and the versioned item definition, including its boundaries in the unfolded score. Keep the item's mutable settings (name, target tempo, archived) and each piece's practice status (`active`, `maintaining`, `paused`) as their own append-only events, apart from the definitions. The latest event for each field wins, and a variant takes its name and tempo from its segment. A piece in the player's library is a record of its own, separate from the stored score. The score is re-read on every load, so how the reader numbers notes and unfolded bars is part of the stored format. Each segment records the score reader version it was defined under and is always read with it. It also records the bars it covers, so a change to how repeats unfold stops with an error on load and never moves a segment silently. Each attempt has an entry in the append-only SQLite log with the following fields.

- The score and segment revisions, practice day, mode (`cold` or `practice`), guidance (`none`, `metronome` or `wait`) and target tempo.
- Raw MIDI messages in capture order, with timestamps relative to the start of the take, the end time and any reported capture failure.
- The passages played, whether the attempt qualified as a cold review, and any indirect credit: the share of each other item's material the take played, such as a variant's segment or a chain holding its bars. The cold-review flag and credit stored with an evaluation are the decisions made when it was saved.
- The evaluator version, grading thresholds, alignment by occurrence, raw metrics and resulting grade or reason the take was ungraded.

Live capture and CLI replay feed the same evaluator. Replaying a take with its original inputs and evaluator must reproduce the same alignment, metrics and grade. After a scoring change, append a new evaluation linked to the original take. Rebuild FSRS history in practice order, by recording time rather than log order, selecting one evaluation for each eligible review. Work out cold reviews and indirect credit again during the rebuild, so that a take imported late from another device counts where it was played.

## Milestones

Milestone 1 tests the riskiest assumption first: that grading from MIDI is reliable. Each later milestone builds on daily use by the first user.

1. **Command-line loop.** ✅ Done, validation complete. Load a MusicXML piece, pick a segment, capture or replay a take, and print a report identifying errors by score position. Save the take and its evaluation in SQLite. The replay checks below determined when the evaluator was ready for scheduling.
2. **Scheduling.** Two top-level modes (**Auto schedule** and **Free play**) over one shared event log; per-piece status (`Active` / `Maintaining` / `Paused`, defaulting to `Paused`); `learner` crate with deterministic FSRS rebuild, probe-first acquisition ladder, basic wait mode, in-session lapse repair, and `all` treated as a `Chain` unlocked by its phrase segments; dynamic time-budgeted `planner` crate with 4-part session arc, adaptive mini-blocks, indirect-credit priority discounting, daily new-material cap, and in-session escape hatches; Desktop Auto-schedule UI (repertoire health, weekly minutes, session flow) plus CLI inspection/status commands (`piano status`, `piano plan`, `piano piece status`). Gate: a week of daily practice without fighting the schedule.
3. **Desktop interface & segment editing.** Tauri with Verovio, wrong notes coloured on the score (came early in milestone 1), plus a visual segment editor where bars are clicked to define custom segment splits, and seams between segments.
4. **Learning from the data.** Refit the FSRS parameters on the first user's attempts, start within-user randomisation, analyse in R.
5. **Later.** Android; formal re-entry diagnostics; the beginner skill graph with generators; reading drills; sight-reading; the polyphonic evaluator for levels 4 and 5.

### Milestone 1 acceptance checks

Status: met. The validation tools described here (`piano validate`, the CLI's `--label`, and disputing findings or adding missed slips in the desktop report) have since been removed; the report keeps only the grade correction, and older logs keep what was recorded. The corpus, the synthetic sweep and the replay of stored takes remain.

Replay a small corpus of scores and timestamped takes automatically through the CLI. Include a clean reference and examples of a substituted, missed or extra note, a hesitation and a stop. Annotate the expected events by bar, beat and repeat occurrence. For real takes, the report shows straight after the take. The player corrects only what is wrong: the grade, a finding that was not a mistake, or a slip the evaluator missed. A report left alone counts as agreement. Recalling and placing every slip before the report was too much work, and slips that were forgotten counted against the evaluator. The cost is that judgements are no longer blind: a player who has seen the report may accept it too readily. Labels given blind with the CLI's `--label`, since removed, counted too. Reserve several real takes for a final check and tune on the remaining examples.

- **Alignment.** On the controlled examples, each injected error must match its annotation in both kind and position. Include a slightly spread block chord and two fast successive notes. Expect one chord in the first case and two attacks in the second.
- **Timing.** Play the same phrase at a uniformly slower tempo and with one added pause. Expect a lower achieved tempo and no hesitation in the first take, and one hesitation at the annotated beat in the second. A written rest of the same length should pass.
- **Replay.** Reload a saved take after closing the CLI and compare its alignment, metrics and grade with the live report. Include an error on the second pass of a repeat and a disconnected input mid-take. The error must identify the correct pass and the interrupted capture must remain ungraded.
- **Synthetic sweep.** Play every repertoire segment, in its hand and tempo variants, with random slips whose truth is known, under steady and human timing (onset jitter, slow tempo drift, a lagging hand). Gate on the share of slips found at the right position and on false alarms per take. Synthetic takes carry the burden of proving recall, since a player who reviews a report rarely notices what it leaves out. Every failing take must be reproducible from a command line, and a failure the sweep finds becomes a named case in the corpus once fixed.
- **Grade rules.** Every grade, in the corpus, the sweep and the event log, must follow the grading rules from its evaluation's findings and metrics. Milestone 1 does not judge whether the rules give the right grades: milestone 4 does, by how well grades predict later attempts.
- **Player agreement.** Before opening the held-out takes, set acceptance thresholds for pitch-error detection by type and location, and for hesitation and stop detection. Report missed events, false alarms and grade disagreements; grade disagreements are for information. Advance to scheduling when the controlled examples and the sweep pass, and the held-out results meet those thresholds.

## Open questions and risks

The biggest risk is the evaluator: if MIDI grades disagree with the player's judgement, the whole schedule rests on bad data.

### Open questions

- [ ] Long-term ceiling: the Clementi sonatinas, or the Bach Inventions and easier Chopin waltzes?
- [ ] Rating thresholds for Again, Hard, Good and Easy, to calibrate from the first weeks of data.
- [ ] The project's own licence: GPL if code from Neothesia or PianoBooster is reused, otherwise free to choose.
- [ ] How many similar new segments to allow per day.

### Risks

- **Evaluator at level 3.** Chords and expressive timing make alignment and timing scores harder.
- **Fingering.** MIDI cannot check it, so bad fingering habits go unseen.
- **Spacing for motor skills.** The evidence is thin, and FSRS's default parameters come from flashcard reviews; they need refitting on piano data.
- **Verovio binding.** The Rust crate is young; building it for Windows and cross-compiling it for Android may cost time. Verovio is LGPL-licensed, as far as I know, which suits an open-source project.
- **Untested ideas.** Look-ahead training by masking and the cap on similar new material are hypotheses; the within-user experiments should test them.
