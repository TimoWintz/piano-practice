# Piano practice app — design notes

Nov 29, 2026 · @Timothée Wintz

## Vision and scope

A native piano practice app that decides what to practise each day with an Anki-style memory model, instead of fixed lessons. It grades every attempt from MIDI and keeps working when practice is irregular.

| Decision | Choice |
| --- | --- |
| Learners | Adults, late beginner to early intermediate; basic notation reading assumed |
| First user | The author, a late beginner who can play some pieces with effort |
| Level ceiling | One level above the first user's current "not yet"; it rises with them |
| Input | MIDI only (digital piano over USB); no microphone |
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
| Interleaving beats blocked practice at retention, and learners misjudge it | [Abushanab & Bishara 2013](https://pubmed.ncbi.nlm.nih.gov/23508339/): 25 trained pianists were faster with blocked melodies during practice but faster with random-order ones 2 days later. [Carter & Grahn 2016](https://www.ncbi.nlm.nih.gov/pmc/articles/PMC4989027/): interleaved pieces rated better whenever ratings differed | The app chooses the order; self-ratings are not used for grading; the app explains why it switches |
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

### Two regimes

- **Acquisition.** The app sets the tempo to keep the success rate in a target band. Wait mode and full feedback are allowed. An item graduates after clean takes at target tempo on at least two different days.
- **Retention.** The item has an FSRS memory state. The first cold attempt of the day is played in keep-going mode, without guidance, and feedback comes after the attempt. Later attempts that day belong to the acquisition loop.

### Grading from MIDI

Each attempt is aligned to the score, then measured:

- wrong, missed and extra notes
- timing residuals around a smoothed tempo curve, so a deliberately slower tempo is not penalised
- hesitations, from long gaps between notes
- synchrony between the hands
- legato and staccato, from note-off times
- evenness, from velocity; voicing at intermediate level
- pedal, from MIDI controller 64

### Mapping a cold attempt to an FSRS rating

| Rating | Cold attempt |
| --- | --- |
| Again | Stopped or restarted |
| Hard | Complete, but with errors or below target tempo |
| Good | Clean at target tempo |
| Easy | Clean, above target tempo, with even timing |

The raw metrics are always logged alongside the rating. The thresholds can then be recalibrated from the learner's own data and the whole history recomputed.

## Scheduling and irregular practice

The planner fills the time the learner has today, and nothing is ever shown as overdue. Retrievability is a continuous function of elapsed time, so a gap of any length is handled the same way.

- **Time budget, not a due list.** The learner says "15 minutes". The planner picks the items with the highest expected benefit per minute, under interleaving constraints and a cap on new material.
- **Priority from model state, not due date.** Priority combines retrievability, the expected stability gain and the learner's goals, such as a recital date. In Anki's backlog simulations, sorting by due date was one of the worst orders.
- **Implicit credit.** An attempt on a chain or a tune also credits its parts and prerequisite skills by a fraction, as in Math Academy's FIRe model.
- **Re-entry after a break.** A 3 to 5 minute diagnostic of cold plays near the edge of competence updates the model. A short consolidation phase follows, then new material. Beginners step back down the skill graph rather than resume where they stopped.
- **No streaks.** Progress shows as repertoire health and weekly minutes, so a missed week does not read as failure.
- **Transparent choices.** Each item shows why it was chosen now. The learner also sees their own retention for interleaved versus blocked passages.
- **N-of-1 experiments.** Some schedule choices are randomised within the user: interleaved versus blocked, short versus long spacing. A hierarchical model pools information across items and pieces.

### Session shape

1. Start with something already stable.
2. Work on new material at the right difficulty.
3. Mix in interleaved reviews.
4. End with an unscored play-through of a piece the learner likes.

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

Everything is written in Rust, and an existing crate covers every part except the aligner. Verovio gives each note one ID shared by the score model and the SVG drawing, so the aligner, the feedback colours and the event log all speak the same IDs.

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
    score/    # MusicXML import, note IDs, hands, segments, unfolded repeats
    midi_io/  # timestamped MIDI input/output (midir)
    eval/     # alignment, metrics, rating mapping
    learner/  # fsrs wrapper, acquisition controller (tempo ladder)
    planner/  # session for a time budget, interleaving constraints
    store/    # append-only SQLite event log, state recomputation
  apps/
    cli/      # milestone 1
    desktop/  # Tauri, later
```

### Aligner

- **Levels 1 to 3.** Group score notes that sound together and played notes whose onsets are close. Align the two sequences by dynamic programming, scoring how well the pitch sets match. The output lists matched, missed and extra notes; the metrics are computed on top.
- **Level 4 and above.** Link [Nakamura's alignment tool](https://midialignment.github.io/demo.html) (C++, MIT licence) through FFI. [Parangonar](https://pypi.org/project/parangonar) is the Python reference to compare against.
- **Repeats** are unfolded at import. Segments are scored separately, which avoids the failures symbolic aligners show on scores with repeats.

### Event log

Every MIDI event of every attempt goes into an append-only SQLite log. The model state is derived from it and can be recomputed whenever the model or the rating thresholds change.

## Milestones

Milestone 1 tests the riskiest assumption first: that grading from MIDI is reliable. Each later milestone builds on daily use by the first user.

1. **Command-line loop.** Load a MusicXML piece, pick a segment, play it, align, print a report, log everything to SQLite. Gate: the grades agree with the player's own judgement of the attempts.
2. **Scheduling.** Daily cold attempt, rating, FSRS update; a session planned for a time budget; the tempo ladder with a click sent over MIDI out. Gate: a week of daily practice without fighting the schedule.
3. **Desktop interface.** Tauri with Verovio, wrong notes coloured on the score, a segment editor where bars are clicked to define segments.
4. **Learning from the data.** Refit the FSRS parameters on the first user's attempts, start within-user randomisation, analyse in R.
5. **Later.** Android; the beginner skill graph with generators; reading drills; sight-reading; the polyphonic evaluator for levels 4 and 5.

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
