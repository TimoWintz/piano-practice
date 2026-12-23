//! Timestamped MIDI takes.
//!
//! A [`RawTake`] holds the MIDI messages of one attempt in capture order,
//! with timestamps in microseconds from the start of the take. Live capture
//! ([`live`], behind the `live` feature) and take files feed the same type, so
//! a replay sees exactly what a live evaluation saw.

#[cfg(feature = "live")]
pub mod live;
pub mod pitch;

pub use pitch::{parse_pitch, pitch_name};

use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use std::path::Path;

pub const TAKE_FORMAT: &str = "piano-take/1";

/// What the device of a take heard by a microphone starts with (see
/// [`RawTake::by_ear`]).
pub const MICROPHONE: &str = "Microphone: ";

/// The lines around a take file written inside another text file, such as
/// a report the desktop app saves: [`RawTake::load`] reads the take
/// between them, so such a file can be replayed as it is.
pub const EMBED_BEGIN: &str = "-----BEGIN piano-take/1-----";
pub const EMBED_END: &str = "-----END piano-take/1-----";

/// The take file between [`EMBED_BEGIN`] and [`EMBED_END`] in `text`, if
/// it has one. Each marker must be a line of its own, and the last take
/// in the file is the one read: text written before it (a comment that
/// quotes another report, say) cannot hide it.
pub fn embedded_take(text: &str) -> Option<&str> {
    let mut lines = Vec::new();
    let mut at = 0;
    for line in text.split_inclusive('\n') {
        lines.push((at, line.trim_end_matches(['\n', '\r'])));
        at += line.len();
    }
    let begin = lines.iter().rposition(|(_, l)| *l == EMBED_BEGIN)?;
    let end = begin
        + 1
        + lines[begin + 1..]
            .iter()
            .position(|(_, l)| *l == EMBED_END)?;
    let start = lines.get(begin + 1).map_or(text.len(), |(a, _)| *a);
    Some(text[start..lines[end].0].trim())
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TimedMessage {
    /// Microseconds from the start of the take.
    pub t_us: u64,
    pub bytes: Vec<u8>,
}

/// A known failure of the capture, such as the device disconnecting.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CaptureFailure {
    pub at_us: u64,
    pub reason: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RawTake {
    pub device: Option<String>,
    pub messages: Vec<TimedMessage>,
    /// End of the take, in microseconds from its start.
    pub end_us: u64,
    pub capture_failure: Option<CaptureFailure>,
}

/// A note reconstructed from note-on/note-off pairs.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PlayedNote {
    pub pitch: u8,
    pub velocity: u8,
    pub channel: u8,
    pub on_us: u64,
    /// `None` if the note was still held when the take ended.
    pub off_us: Option<u64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PedalChange {
    pub t_us: u64,
    pub value: u8,
}

impl RawTake {
    /// Whether the take was heard by a microphone rather than sent by the
    /// piano: only its notes and when they start are known, not how hard or
    /// how long the keys were pressed, nor the pedal.
    pub fn by_ear(&self) -> bool {
        self.device
            .as_ref()
            .is_some_and(|d| d.starts_with(MICROPHONE))
    }

    /// Notes in onset order (ties broken by pitch), and sustain-pedal changes.
    pub fn notes_and_pedal(&self) -> (Vec<PlayedNote>, Vec<PedalChange>) {
        let mut notes: Vec<PlayedNote> = Vec::new();
        let mut pedal = Vec::new();
        // (channel, pitch) -> indices of sounding notes, oldest first
        let mut sounding: std::collections::HashMap<(u8, u8), Vec<usize>> = Default::default();
        for m in &self.messages {
            let Some(&status) = m.bytes.first() else {
                continue;
            };
            let kind = status & 0xF0;
            let ch = status & 0x0F;
            match (kind, m.bytes.get(1), m.bytes.get(2)) {
                (0x90, Some(&p), Some(&v)) if v > 0 => {
                    sounding.entry((ch, p)).or_default().push(notes.len());
                    notes.push(PlayedNote {
                        pitch: p,
                        velocity: v,
                        channel: ch,
                        on_us: m.t_us,
                        off_us: None,
                    });
                }
                (0x80, Some(&p), _) | (0x90, Some(&p), Some(0)) => {
                    if let Some(v) = sounding.get_mut(&(ch, p)) {
                        if !v.is_empty() {
                            let i = v.remove(0);
                            notes[i].off_us = Some(m.t_us);
                        }
                    }
                }
                (0xB0, Some(64), Some(&v)) => pedal.push(PedalChange {
                    t_us: m.t_us,
                    value: v,
                }),
                _ => {}
            }
        }
        notes.sort_by_key(|n| (n.on_us, n.pitch));
        (notes, pedal)
    }

    pub fn load(path: &Path) -> Result<RawTake> {
        let text =
            std::fs::read_to_string(path).with_context(|| format!("reading {}", path.display()))?;
        // A report with a take inside it reads as that take.
        let json = embedded_take(&text).unwrap_or(&text);
        Self::from_json(json).with_context(|| format!("parsing take {}", path.display()))
    }

    pub fn from_json(text: &str) -> Result<RawTake> {
        let f: TakeFile = serde_json::from_str(text)?;
        if f.format != TAKE_FORMAT {
            bail!(
                "unknown take format {:?} (expected {TAKE_FORMAT:?})",
                f.format
            );
        }
        let mut messages: Vec<TimedMessage> = f
            .messages
            .into_iter()
            .map(|(t_us, bytes)| TimedMessage { t_us, bytes })
            .collect();
        for n in f.notes {
            let pitch =
                parse_pitch(&n.pitch).with_context(|| format!("bad pitch {:?}", n.pitch))?;
            let on = (n.t_ms * 1000.0).round().max(0.0) as u64;
            let off = on + (n.dur_ms * 1000.0).round().max(1.0) as u64;
            messages.push(TimedMessage {
                t_us: on,
                bytes: vec![0x90, pitch, n.vel.unwrap_or(64).clamp(1, 127)],
            });
            messages.push(TimedMessage {
                t_us: off,
                bytes: vec![0x80, pitch, 0],
            });
        }
        // Capture order is time order; keep note-offs before note-ons at the same instant.
        messages.sort_by_key(|m| {
            (
                m.t_us,
                (m.bytes.first().copied().unwrap_or(0) & 0xF0) != 0x80,
            )
        });
        let last = messages.last().map_or(0, |m| m.t_us);
        let end_us = f.end_us.unwrap_or(last).max(last);
        Ok(RawTake {
            device: f.device,
            messages,
            end_us,
            capture_failure: f.capture_failure,
        })
    }

    pub fn to_json(&self) -> String {
        let f = TakeFile {
            format: TAKE_FORMAT.to_string(),
            device: self.device.clone(),
            end_us: Some(self.end_us),
            capture_failure: self.capture_failure.clone(),
            messages: self
                .messages
                .iter()
                .map(|m| (m.t_us, m.bytes.clone()))
                .collect(),
            notes: vec![],
        };
        let mut s = String::from("{\n");
        s += &format!(
            "  \"format\": {},\n",
            serde_json::to_string(&f.format).unwrap()
        );
        s += &format!(
            "  \"device\": {},\n",
            serde_json::to_string(&f.device).unwrap()
        );
        s += &format!("  \"end_us\": {},\n", self.end_us);
        s += &format!(
            "  \"capture_failure\": {},\n",
            serde_json::to_string(&f.capture_failure).unwrap()
        );
        s += "  \"messages\": [";
        for (i, (t, b)) in f.messages.iter().enumerate() {
            s += if i == 0 { "\n    " } else { ",\n    " };
            s += &format!("[{t}, {}]", serde_json::to_string(b).unwrap());
        }
        s += if f.messages.is_empty() {
            "]\n}\n"
        } else {
            "\n  ]\n}\n"
        };
        s
    }
}

/// The on-disk take format (`piano-take/1`).
///
/// Saved and synthetic takes use `messages` (`[t_us, [status, data...]]`).
/// Hand-written takes may use `notes` instead, which are converted to
/// note-on/note-off pairs.
#[derive(Serialize, Deserialize)]
struct TakeFile {
    format: String,
    #[serde(default)]
    device: Option<String>,
    #[serde(default)]
    end_us: Option<u64>,
    #[serde(default)]
    capture_failure: Option<CaptureFailure>,
    #[serde(default)]
    messages: Vec<(u64, Vec<u8>)>,
    #[serde(default)]
    notes: Vec<NoteSpec>,
}

#[derive(Serialize, Deserialize)]
struct NoteSpec {
    t_ms: f64,
    pitch: String,
    dur_ms: f64,
    #[serde(default)]
    vel: Option<u8>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notes_pair_on_and_off() {
        let t = RawTake::from_json(
            r#"{"format":"piano-take/1","messages":[[0,[144,60,70]],[100,[144,64,60]],[400,[128,60,0]],[500,[144,64,0]],[600,[176,64,127]],[900,[144,67,50]]]}"#,
        )
        .unwrap();
        let (notes, pedal) = t.notes_and_pedal();
        assert_eq!(notes.len(), 3);
        assert_eq!((notes[0].pitch, notes[0].off_us), (60, Some(400)));
        assert_eq!((notes[1].pitch, notes[1].off_us), (64, Some(500)));
        assert_eq!(notes[2].off_us, None);
        assert_eq!(
            pedal,
            vec![PedalChange {
                t_us: 600,
                value: 127
            }]
        );
        assert_eq!(t.end_us, 900);
    }

    #[test]
    fn hand_written_notes_and_round_trip() {
        let t = RawTake::from_json(
            r#"{"format":"piano-take/1","end_us":2000000,"notes":[{"t_ms":0,"pitch":"C4","dur_ms":400,"vel":70},{"t_ms":500,"pitch":"E4","dur_ms":400}]}"#,
        )
        .unwrap();
        assert_eq!(t.messages.len(), 4);
        let back = RawTake::from_json(&t.to_json()).unwrap();
        assert_eq!(back, t);
    }

    #[test]
    fn a_take_inside_a_report_loads() {
        let t = RawTake::from_json(
            r#"{"format":"piano-take/1","messages":[[0,[144,60,70]],[400,[128,60,0]]]}"#,
        )
        .unwrap();
        let text = format!(
            "Comment: fine\n\n{EMBED_BEGIN}\n{}{EMBED_END}\n",
            t.to_json()
        );
        assert_eq!(embedded_take("no take here"), None);
        // Markers inside lines are not markers, and an earlier pair (a
        // quoted take) does not hide the take.
        let quoted = format!("> {EMBED_BEGIN}\n{EMBED_BEGIN}\nnot json\n{EMBED_END}\n{text}");
        assert_eq!(
            RawTake::from_json(embedded_take(&quoted).unwrap()).unwrap(),
            t
        );
        assert_eq!(embedded_take(&format!("{EMBED_BEGIN}\n{{}}\n")), None);
        let dir = std::env::temp_dir().join(format!("midi-io-embed-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("report.txt");
        std::fs::write(&p, text).unwrap();
        assert_eq!(RawTake::load(&p).unwrap(), t);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
