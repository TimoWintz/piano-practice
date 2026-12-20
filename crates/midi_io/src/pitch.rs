//! Pitch names: MIDI note numbers written as `C4`, `F#3`, `Bb2`.

/// MIDI pitch from a name such as `C4`, `F#3`, `Bb2` (C4 = 60).
pub fn parse_pitch(s: &str) -> Option<u8> {
    let s = s.trim();
    if let Ok(n) = s.parse::<u8>() {
        return (n < 128).then_some(n);
    }
    let mut chars = s.chars();
    let step = chars.next()?.to_ascii_uppercase();
    let base = step_semitone(step)?;
    let rest: String = chars.collect();
    let (alter, octave) = split_alter(&rest);
    let octave: i32 = octave.parse().ok()?;
    let midi = (octave + 1) * 12 + base + alter;
    (0..128).contains(&midi).then_some(midi as u8)
}

fn split_alter(rest: &str) -> (i32, &str) {
    let mut alter = 0;
    let mut idx = 0;
    for (i, c) in rest.char_indices() {
        match c {
            '#' => alter += 1,
            'b' => alter -= 1,
            _ => {
                idx = i;
                return (alter, &rest[idx..]);
            }
        }
        idx = i + c.len_utf8();
    }
    (alter, &rest[idx..])
}

fn step_semitone(step: char) -> Option<i32> {
    Some(match step {
        'C' => 0,
        'D' => 2,
        'E' => 4,
        'F' => 5,
        'G' => 7,
        'A' => 9,
        'B' => 11,
        _ => return None,
    })
}

/// Name of a MIDI pitch, with sharps (60 = `C4`).
pub fn pitch_name(p: u8) -> String {
    const NAMES: [&str; 12] = [
        "C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B",
    ];
    format!("{}{}", NAMES[(p % 12) as usize], (p as i32) / 12 - 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_round_trip() {
        assert_eq!(parse_pitch("C4"), Some(60));
        assert_eq!(parse_pitch("A4"), Some(69));
        assert_eq!(parse_pitch("Bb2"), Some(46));
        assert_eq!(parse_pitch("F#3"), Some(54));
        assert_eq!(parse_pitch("64"), Some(64));
        assert_eq!(parse_pitch("C-1"), Some(0));
        for p in 0..128u8 {
            assert_eq!(parse_pitch(&pitch_name(p)), Some(p));
        }
    }
}
