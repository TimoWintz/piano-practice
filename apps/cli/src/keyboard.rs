//! A virtual piano on the computer keyboard, to try `record` without a
//! MIDI piano.
//!
//! Two rows of letters are the white keys, as on a tracker or a DAW, and the
//! row above each holds the black keys. The take is built from key presses
//! and releases on the take's clock, and goes through the same pipeline as a
//! take from the piano. With a MIDI output (a software synth, or the piano
//! itself), the notes and the count-in clicks are heard.
//!
//! Terminals report key releases on Windows, and elsewhere only when they
//! speak the kitty keyboard protocol (kitty, WezTerm, foot, Ghostty,
//! Alacritty, recent iTerm2). In other terminals every note lasts
//! [`TAP_US`], and a held key repeats.

use crate::live::RecordArgs;
use anyhow::{bail, Result};
use midi_io::RawTake;
use practice::capture::{CaptureEvent, Sink};
use practice::cue::Cue;
use score::pitch_name;
use std::io::{IsTerminal, Write};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc};
use std::time::{Duration, Instant};

#[derive(clap::ValueEnum, Clone, Copy, Debug, PartialEq, Eq)]
pub enum Layout {
    Azerty,
    Qwerty,
    Qwertz,
}

impl Layout {
    /// The lower and upper rows, from C up to the E an octave and a third
    /// above. The upper row starts an octave above the lower one.
    fn rows(self) -> [&'static str; 2] {
        match self {
            Layout::Azerty => ["wsxdcvgbhnj,;l:m!", "aéz\"er(t-yèuiçoàp"],
            Layout::Qwerty => ["zsxdcvgbhnjm,l.;/", "q2w3er5t6y7ui9o0p"],
            Layout::Qwertz => ["ysxdcvgbhnjm,l.ö-", "q2w3er5t6z7ui9o0p"],
        }
    }

    /// Offset in semitones from the lowest key.
    fn offset(self, c: char) -> Option<u8> {
        let c = c.to_lowercase().next()?;
        let [lower, upper] = self.rows();
        if let Some(i) = lower.chars().position(|k| k == c) {
            return Some(i as u8);
        }
        if let Some(i) = upper.chars().position(|k| k == c) {
            return Some(12 + i as u8);
        }
        // AZERTY with Shift or Caps Lock: the number row gives digits.
        if self == Layout::Azerty {
            return "2.3..5.6.7..9.0"
                .chars()
                .position(|k| k == c && k != '.')
                .map(|i| 13 + i as u8);
        }
        None
    }

    fn name(self) -> &'static str {
        match self {
            Layout::Azerty => "AZERTY",
            Layout::Qwerty => "QWERTY",
            Layout::Qwertz => "QWERTZ",
        }
    }
}

/// Semitones covered by the keys, lowest to highest.
const SPAN: u8 = 28;
/// Length of a note when the terminal does not report key releases.
pub const TAP_US: u64 = 250_000;
const VELOCITY: u8 = 80;
const CHANNEL: u8 = 0;

fn is_black(semitone: u8) -> bool {
    matches!(semitone % 12, 1 | 3 | 6 | 8 | 10)
}

/// A key the player pressed, as the terminal reported it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Press,
    Release,
}

/// A MIDI message at a time in microseconds.
pub type Timed = (u64, [u8; 3]);

/// Turns key presses into MIDI messages.
pub struct Player {
    layout: Layout,
    /// Pitch of the lowest key (always a C).
    base: u8,
    /// Whether the terminal reports releases. Without them, notes end after
    /// [`TAP_US`].
    releases: bool,
    /// Sounding notes: (key offset, pitch, end time without releases).
    held: Vec<(u8, u8, u64)>,
    pedal: bool,
}

impl Player {
    pub fn new(layout: Layout, range: Option<(u8, u8)>, releases: bool) -> Self {
        Player {
            layout,
            base: base_for(range),
            releases,
            held: Vec::new(),
            pedal: false,
        }
    }

    /// A key event. Returns the messages to sound, and the pitch started.
    pub fn key(&mut self, c: char, action: Action, t_us: u64) -> (Vec<Timed>, Option<u8>) {
        let mut out = Vec::new();
        let Some(off) = self.layout.offset(c) else {
            return (out, None);
        };
        let held = self.held.iter().position(|h| h.0 == off);
        match (action, held) {
            // A key held down repeats; with releases, that is not a new note.
            (Action::Press, Some(_)) if self.releases => (out, None),
            (Action::Press, held) => {
                if let Some(i) = held {
                    let (_, p, _) = self.held.remove(i);
                    out.push((t_us, [0x80 | CHANNEL, p, 0]));
                }
                let p = self.base + off;
                out.push((t_us, [0x90 | CHANNEL, p, VELOCITY]));
                self.held.push((off, p, t_us + TAP_US));
                (out, Some(p))
            }
            (Action::Release, Some(i)) => {
                let (_, p, _) = self.held.remove(i);
                out.push((t_us, [0x80 | CHANNEL, p, 0]));
                (out, None)
            }
            (Action::Release, None) => (out, None),
        }
    }

    /// The sustain pedal: held with releases, toggled without.
    pub fn pedal(&mut self, action: Action, t_us: u64) -> Vec<Timed> {
        let down = match (action, self.releases) {
            (Action::Press, true) => true,
            (Action::Release, true) => false,
            (Action::Press, false) => !self.pedal,
            (Action::Release, false) => return Vec::new(),
        };
        let mut out = Vec::new();
        if down != self.pedal {
            self.pedal = down;
            let v = if down { 127 } else { 0 };
            out.push((t_us, [0xB0 | CHANNEL, 64, v]));
        }
        out
    }

    /// Without releases, end the notes whose time is up.
    pub fn tick(&mut self, t_us: u64) -> Vec<Timed> {
        let mut out = Vec::new();
        if self.releases {
            return out;
        }
        while let Some(i) = self.held.iter().position(|h| h.2 <= t_us) {
            let (_, p, end) = self.held.remove(i);
            out.push((end, [0x80 | CHANNEL, p, 0]));
        }
        out
    }

    /// Move the keys by `octaves`; returns whether they moved.
    pub fn shift(&mut self, octaves: i8) -> bool {
        let base = self.base as i16 + 12 * octaves as i16;
        if !(12..=(127 - SPAN as i16)).contains(&base) {
            return false;
        }
        self.base = base as u8;
        true
    }

    fn range(&self) -> String {
        format!("{}–{}", pitch_name(self.base), pitch_name(self.base + SPAN))
    }

    /// The two rows of keys, black keys above white ones.
    fn diagram(&self) -> Vec<String> {
        let mut lines = Vec::new();
        for (r, row) in self.layout.rows().iter().enumerate() {
            let mut top = String::from(" ");
            let mut bottom = String::new();
            for (i, c) in row.chars().enumerate() {
                if is_black(i as u8) {
                    top.push(c);
                    top.push(' ');
                } else {
                    if i > 0 && !is_black(i as u8 - 1) {
                        top.push_str("  ");
                    }
                    bottom.push(c);
                    bottom.push(' ');
                }
            }
            let lo = self.base + 12 * r as u8;
            let hi = lo + 16;
            lines.push(format!("    {}", top.trim_end()));
            lines.push(format!(
                "    {}  {}–{}",
                bottom.trim_end(),
                pitch_name(lo),
                pitch_name(hi)
            ));
        }
        lines
    }
}

/// The lowest C that puts the segment's lowest note on the keys.
fn base_for(range: Option<(u8, u8)>) -> u8 {
    match range {
        None => 48,
        Some((lo, _)) => (lo / 12 * 12).clamp(12, 96),
    }
}

/// Restores the terminal however the take ends.
struct RawMode {
    enhanced: bool,
}

impl Drop for RawMode {
    fn drop(&mut self) {
        if self.enhanced {
            let _ = crossterm::execute!(
                std::io::stdout(),
                crossterm::event::PopKeyboardEnhancementFlags
            );
        }
        let _ = crossterm::terminal::disable_raw_mode();
    }
}

/// What happens during the take, printed for a terminal in raw mode.
fn print(e: CaptureEvent) {
    match e {
        CaptureEvent::Opened { .. }
        | CaptureEvent::Tick { .. }
        | CaptureEvent::Bar { .. }
        | CaptureEvent::Note { .. }
        | CaptureEvent::EchoesRemoved { .. }
        | CaptureEvent::CaptureFailed { .. } => {}
        CaptureEvent::ClickOutput { output } => eprint!("(Sound: {output}.)\r\n"),
        CaptureEvent::NoClickOutput { reason } => {
            eprint!("({reason}. Choose an output with --click-port, see `piano ports`.)\r\n")
        }
        CaptureEvent::Ready => eprint!("Play when ready.\r\n"),
        CaptureEvent::Count { n, i, .. } => eprint!("{}{n} ", if i == 0 { "  " } else { "" }),
        CaptureEvent::Play { .. } => eprint!(" play!\r\n"),
        CaptureEvent::End => eprint!("End of the segment.\r\n"),
        CaptureEvent::WaitFor { .. } | CaptureEvent::WrongKey { .. } | CaptureEvent::Completed => {
            if let Some(l) = e.wait_line() {
                eprint!("{l}\r\n");
            }
        }
    }
    let _ = std::io::stderr().flush();
}

pub fn record(cue: &Cue, args: &RecordArgs) -> Result<RawTake> {
    use crossterm::event::{self, Event, KeyCode, KeyEventKind, KeyModifiers};

    if !std::io::stdin().is_terminal() {
        bail!("--keyboard reads the keys from a terminal, and stdin is not one");
    }
    crossterm::terminal::enable_raw_mode()?;
    let mut raw_mode = RawMode { enhanced: false };
    let releases = if cfg!(windows) {
        true
    } else if std::io::stdout().is_terminal()
        && crossterm::terminal::supports_keyboard_enhancement().unwrap_or(false)
    {
        raw_mode.enhanced = crossterm::execute!(
            std::io::stdout(),
            event::PushKeyboardEnhancementFlags(
                // Text keys report their releases only as escape codes.
                event::KeyboardEnhancementFlags::DISAMBIGUATE_ESCAPE_CODES
                    | event::KeyboardEnhancementFlags::REPORT_EVENT_TYPES
                    | event::KeyboardEnhancementFlags::REPORT_ALL_KEYS_AS_ESCAPE_CODES
            )
        )
        .is_ok();
        raw_mode.enhanced
    } else {
        false
    };
    let mut player = Player::new(args.layout, cue.range, releases);

    // Raw mode: every line ends with "\r\n".
    let mut text = cue.lines();
    text.push(format!("Computer keyboard ({}):", args.layout.name()));
    text.extend(player.diagram());
    text.push(String::from(
        "←/→ change the octave and the space bar is the sustain pedal.",
    ));
    if !releases {
        text.push(format!(
            "This terminal does not report key releases: every note lasts {} ms, and the pedal toggles.",
            TAP_US / 1000
        ));
    }
    text.push(args.starts_now("Enter or Esc"));
    for l in &text {
        eprint!("{l}\r\n");
    }

    let device = format!("computer keyboard ({})", args.layout.name());
    let stop = Arc::new(AtomicBool::new(false));
    let (tx, rx) = mpsc::channel();
    let recorder = {
        let (cue, settings, stop) = (cue.clone(), args.settings(), stop.clone());
        std::thread::spawn(move || {
            practice::capture::record_virtual(
                &cue,
                &settings,
                &device,
                true,
                rx,
                stop,
                Arc::new(print) as Sink,
            )
        })
    };

    let clock = Instant::now();
    let us = |at: Instant| at.saturating_duration_since(clock).as_micros() as u64;
    let send = |msgs: Vec<Timed>| {
        for (t, m) in msgs {
            let _ = tx.send((clock + Duration::from_micros(t), m.to_vec()));
        }
    };
    let mut cancelled = false;
    // The recorder ends the take at the end of the segment, on the silence
    // timeout or the time limit.
    while !recorder.is_finished() {
        send(player.tick(us(Instant::now())));
        if !event::poll(Duration::from_millis(5))? {
            continue;
        }
        let Event::Key(k) = event::read()? else {
            continue;
        };
        let t = us(Instant::now());
        let action = match k.kind {
            KeyEventKind::Press => Action::Press,
            KeyEventKind::Release => Action::Release,
            KeyEventKind::Repeat => continue,
        };
        match k.code {
            KeyCode::Char('c') if k.modifiers.contains(KeyModifiers::CONTROL) => {
                cancelled = true;
                break;
            }
            KeyCode::Enter | KeyCode::Esc if action == Action::Press => break,
            KeyCode::Left | KeyCode::Down | KeyCode::Right | KeyCode::Up
                if action == Action::Press =>
            {
                let up = matches!(k.code, KeyCode::Right | KeyCode::Up);
                if player.shift(if up { 1 } else { -1 }) {
                    eprint!("[{}] ", player.range());
                }
            }
            KeyCode::Char(' ') => {
                let msgs = player.pedal(action, t);
                if let Some((_, m)) = msgs.first() {
                    eprint!("{} ", if m[2] > 0 { "Ped." } else { "*" });
                }
                send(msgs);
            }
            KeyCode::Char(c) => {
                let (msgs, started) = player.key(c, action, t);
                if let Some(p) = started {
                    eprint!("{} ", pitch_name(p));
                }
                send(msgs);
            }
            _ => {}
        }
        let _ = std::io::stderr().flush();
    }
    stop.store(true, Ordering::SeqCst);
    let raw = recorder.join();
    drop(raw_mode);
    eprintln!();
    if cancelled {
        bail!("take cancelled");
    }
    match raw {
        Ok(raw) => raw,
        Err(_) => bail!("the recorder stopped unexpectedly"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_layout_covers_the_span_once() {
        for layout in [Layout::Azerty, Layout::Qwerty, Layout::Qwertz] {
            let [lower, upper] = layout.rows();
            assert_eq!(lower.chars().count(), 17, "{layout:?}");
            assert_eq!(upper.chars().count(), 17, "{layout:?}");
            for (i, c) in lower.chars().enumerate() {
                assert_eq!(layout.offset(c), Some(i as u8), "{layout:?} {c}");
            }
            for (i, c) in upper.chars().enumerate() {
                assert_eq!(layout.offset(c), Some(12 + i as u8), "{layout:?} {c}");
            }
        }
        assert_eq!(Layout::Azerty.offset('W'), Some(0));
        assert_eq!(Layout::Azerty.offset('5'), Some(18));
        assert_eq!(Layout::Azerty.offset('0'), Some(27));
        assert_eq!(Layout::Azerty.offset('.'), None);
        assert_eq!(Layout::Qwerty.offset('k'), None);
    }

    #[test]
    fn keys_start_at_the_segments_lowest_c() {
        assert_eq!(base_for(Some((45, 72))), 36); // A2 → C2
        assert_eq!(base_for(Some((60, 76))), 60);
        assert_eq!(base_for(None), 48);
        assert_eq!(base_for(Some((2, 10))), 12);
    }

    #[test]
    fn presses_and_releases_make_a_take() {
        let mut p = Player::new(Layout::Qwerty, Some((60, 72)), true);
        let (m, started) = p.key('z', Action::Press, 1000);
        assert_eq!(
            (m.clone(), started),
            (vec![(1000, [0x90, 60, VELOCITY])], Some(60))
        );
        let mut all = m;
        // The terminal repeating a held key adds nothing.
        assert!(p.key('z', Action::Press, 1500).0.is_empty());
        all.extend(p.key('e', Action::Press, 2000).0); // E5, upper row
        all.extend(p.key('Z', Action::Release, 3000).0);
        all.extend(p.key('e', Action::Release, 4000).0);
        all.extend(p.pedal(Action::Press, 4500));
        all.extend(p.pedal(Action::Release, 5000));
        let take = RawTake {
            messages: all
                .iter()
                .map(|(t, b)| midi_io::TimedMessage {
                    t_us: *t,
                    bytes: b.to_vec(),
                })
                .collect(),
            end_us: 6000,
            ..RawTake::default()
        };
        let (notes, pedal) = take.notes_and_pedal();
        let got: Vec<_> = notes.iter().map(|n| (n.pitch, n.on_us, n.off_us)).collect();
        assert_eq!(got, vec![(60, 1000, Some(3000)), (76, 2000, Some(4000))]);
        assert_eq!(pedal.len(), 2);
    }

    #[test]
    fn without_releases_notes_are_taps() {
        let mut p = Player::new(Layout::Azerty, Some((60, 72)), false);
        p.key('w', Action::Press, 0);
        assert!(p.tick(TAP_US - 1).is_empty());
        // The note ends on time, even when noticed late.
        assert_eq!(p.tick(TAP_US + 7000), vec![(TAP_US, [0x80, 60, 0])]);
        // A repeat while it sounds restarts it.
        p.key('w', Action::Press, 1_000_000);
        let (m, _) = p.key('w', Action::Press, 1_100_000);
        assert_eq!(
            m,
            vec![
                (1_100_000, [0x80, 60, 0]),
                (1_100_000, [0x90, 60, VELOCITY])
            ]
        );
        // The pedal toggles.
        assert_eq!(p.pedal(Action::Press, 0), vec![(0, [0xB0, 64, 127])]);
        assert_eq!(p.pedal(Action::Press, 0), vec![(0, [0xB0, 64, 0])]);
    }

    #[test]
    fn octave_shift_stays_on_the_midi_range() {
        let mut p = Player::new(Layout::Qwerty, Some((24, 30)), true);
        assert!(p.shift(-1));
        assert!(!p.shift(-1));
        assert_eq!(p.base, 12);
        let mut p = Player::new(Layout::Qwerty, Some((96, 100)), true);
        assert!(!p.shift(1));
    }

    #[test]
    fn diagram_puts_black_keys_between_white_ones() {
        let p = Player::new(Layout::Qwerty, Some((48, 60)), true);
        let d = p.diagram();
        assert_eq!(d[0], "     s d   g h j   l ;");
        assert_eq!(d[1], "    z x c v b n m , . /  C3–E4");
        assert_eq!(d[3], "    q w e r t y u i o p  C4–E5");
    }
}
