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

use crate::live::{count_in, CountIn, Cue, RecordArgs, Sink};
use anyhow::{bail, Result};
use midi_io::{RawTake, TimedMessage};
use score::pitch_name;
use std::io::{IsTerminal, Write};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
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

/// Turns key presses into MIDI messages on the take's clock.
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
    pub messages: Vec<TimedMessage>,
}

impl Player {
    pub fn new(layout: Layout, range: Option<(u8, u8)>, releases: bool) -> Self {
        Player {
            layout,
            base: base_for(range),
            releases,
            held: Vec::new(),
            pedal: false,
            messages: Vec::new(),
        }
    }

    fn emit(&mut self, t_us: u64, bytes: [u8; 3], out: &mut Vec<[u8; 3]>) {
        self.messages.push(TimedMessage {
            t_us,
            bytes: bytes.to_vec(),
        });
        out.push(bytes);
    }

    /// A key event. Returns the messages to sound, and the pitch started.
    pub fn key(&mut self, c: char, action: Action, t_us: u64) -> (Vec<[u8; 3]>, Option<u8>) {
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
                    self.emit(t_us, [0x80 | CHANNEL, p, 0], &mut out);
                }
                let p = self.base + off;
                self.emit(t_us, [0x90 | CHANNEL, p, VELOCITY], &mut out);
                self.held.push((off, p, t_us + TAP_US));
                (out, Some(p))
            }
            (Action::Release, Some(i)) => {
                let (_, p, _) = self.held.remove(i);
                self.emit(t_us, [0x80 | CHANNEL, p, 0], &mut out);
                (out, None)
            }
            (Action::Release, None) => (out, None),
        }
    }

    /// The sustain pedal: held with releases, toggled without.
    pub fn pedal(&mut self, action: Action, t_us: u64) -> Vec<[u8; 3]> {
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
            self.emit(t_us, [0xB0 | CHANNEL, 64, v], &mut out);
        }
        out
    }

    /// Without releases, end the notes whose time is up.
    pub fn tick(&mut self, t_us: u64) -> Vec<[u8; 3]> {
        let mut out = Vec::new();
        if self.releases {
            return out;
        }
        while let Some(i) = self.held.iter().position(|h| h.2 <= t_us) {
            let (_, p, end) = self.held.remove(i);
            self.emit(end, [0x80 | CHANNEL, p, 0], &mut out);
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

    /// Messages that silence an output, without recording them.
    fn silence(&self) -> Vec<[u8; 3]> {
        let mut v: Vec<[u8; 3]> = self.held.iter().map(|h| [0x80 | CHANNEL, h.1, 0]).collect();
        if self.pedal {
            v.push([0xB0 | CHANNEL, 64, 0]);
        }
        v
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

#[cfg(feature = "live")]
fn sound_output(port: Option<&str>) -> Option<Sink> {
    match midi_io::live::open_output(port, None) {
        Ok(Some(mut o)) => {
            eprintln!("Sound: MIDI output {:?}.", o.name);
            Some(Box::new(move |b: &[u8]| o.send(b).is_ok()))
        }
        Ok(None) => {
            eprintln!("(No MIDI output picked, so no sound: choose one with --click-port, see `piano ports`.)");
            None
        }
        Err(e) => {
            eprintln!("({e:#}: no sound.)");
            None
        }
    }
}

#[cfg(not(feature = "live"))]
fn sound_output(_: Option<&str>) -> Option<Sink> {
    None
}

pub fn record(cue: &Cue, args: &RecordArgs) -> Result<RawTake> {
    use crossterm::event::{self, Event, KeyCode, KeyEventKind, KeyModifiers};

    if !std::io::stdin().is_terminal() {
        bail!("--keyboard reads the keys from a terminal, and stdin is not one");
    }
    let sink: Arc<Mutex<Option<Sink>>> =
        Arc::new(Mutex::new(sound_output(args.click_port.as_deref())));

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
    let mut text = cue.lines.clone();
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
    text.push(format!(
        "Recording starts now. Press Enter or Esc when you have finished{}.",
        if args.silence > 0.0 {
            format!(", or stop playing for {} s", args.silence)
        } else {
            String::new()
        }
    ));
    for l in &text {
        eprint!("{l}\r\n");
    }

    let start = Instant::now();
    let stop = Arc::new(AtomicBool::new(false));
    let done = Arc::new(AtomicBool::new(false));
    let clicker = {
        let (stop, done) = (stop.clone(), done.clone());
        let c = CountIn::of(cue, args);
        let has_sound = sink.lock().unwrap().is_some();
        let out = (has_sound && c.sound.notes().is_some()).then(|| {
            let sink = sink.clone();
            Box::new(move |b: &[u8]| sink.lock().unwrap().as_mut().is_some_and(|s| s(b))) as Sink
        });
        std::thread::spawn(move || {
            if c.count == 0 && !c.metronome {
                eprint!("Play when ready.\r\n");
            } else {
                count_in(&c, out, start, &stop, &done, "\r\n");
            }
        })
    };

    let send = |msgs: Vec<[u8; 3]>| {
        if let Some(s) = sink.lock().unwrap().as_mut() {
            for m in msgs {
                s(&m);
            }
        }
    };
    let us = |at: Instant| at.saturating_duration_since(start).as_micros() as u64;
    let mut last_input: Option<Instant> = None;
    let mut cancelled = false;
    loop {
        let now = Instant::now();
        send(player.tick(us(now)));
        if args
            .seconds
            .is_some_and(|s| now.duration_since(start).as_secs_f64() >= s)
        {
            break;
        }
        if args.silence > 0.0
            && last_input.is_some_and(|l| now.duration_since(l).as_secs_f64() >= args.silence)
        {
            break;
        }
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
                if let Some(m) = msgs.first() {
                    eprint!("{} ", if m[2] > 0 { "Ped." } else { "*" });
                }
                send(msgs);
                last_input = Some(Instant::now());
            }
            KeyCode::Char(c) => {
                let (msgs, started) = player.key(c, action, t);
                if !msgs.is_empty() {
                    last_input = Some(Instant::now());
                }
                if let Some(p) = started {
                    eprint!("{} ", pitch_name(p));
                }
                send(msgs);
            }
            _ => {}
        }
        let _ = std::io::stderr().flush();
    }
    let end_us = us(Instant::now());
    done.store(true, Ordering::SeqCst);
    stop.store(true, Ordering::SeqCst);
    let _ = clicker.join();
    send(player.silence());
    drop(raw_mode);
    eprintln!();
    if cancelled {
        bail!("take cancelled");
    }
    let mut messages = player.messages;
    messages.sort_by_key(|m| m.t_us);
    let last = messages.last().map_or(0, |m| m.t_us);
    Ok(RawTake {
        device: Some(format!("computer keyboard ({})", args.layout.name())),
        messages,
        end_us: end_us.max(last),
        capture_failure: None,
    })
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
        assert_eq!((m, started), (vec![[0x90, 60, VELOCITY]], Some(60)));
        // The terminal repeating a held key adds nothing.
        assert!(p.key('z', Action::Press, 1500).0.is_empty());
        p.key('e', Action::Press, 2000); // E5, upper row
        p.key('Z', Action::Release, 3000);
        p.key('e', Action::Release, 4000);
        p.pedal(Action::Press, 4500);
        p.pedal(Action::Release, 5000);
        let take = RawTake {
            messages: p.messages.clone(),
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
        assert_eq!(p.tick(TAP_US + 7000), vec![[0x80, 60, 0]]);
        assert_eq!(p.messages.last().unwrap().t_us, TAP_US);
        // A repeat while it sounds restarts it.
        p.key('w', Action::Press, 1_000_000);
        let (m, _) = p.key('w', Action::Press, 1_100_000);
        assert_eq!(m, vec![[0x80, 60, 0], [0x90, 60, VELOCITY]]);
        // The pedal toggles.
        assert_eq!(p.pedal(Action::Press, 0), vec![[0xB0, 64, 127]]);
        assert_eq!(p.pedal(Action::Press, 0), vec![[0xB0, 64, 0]]);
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
