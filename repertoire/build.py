#!/usr/bin/env python3
"""Build the starter repertoire's MusicXML from Mutopia LilyPond sources.

    python3 repertoire/build.py            # build scores/ and check them
    python3 repertoire/build.py --check    # only check that scores/ is current

The LilyPond files are read as text by a small reader for the subset these
pieces use (relative octaves, chords, ties, tuplets, volta repeats with
alternatives, two-voice passages, cross-staff notes, time changes). Nothing
in them is executed. Grace notes and ornaments are left out: these are plain
practice editions.

Every piece is checked against the MIDI file Mutopia rendered with LilyPond
from the same source: each note must match in pitch, onset and duration.

Standard library only; no LilyPond installation needed.
"""

import json
import math
import re
import struct
import sys
from fractions import Fraction as F
from pathlib import Path

HERE = Path(__file__).resolve().parent

# ---------------------------------------------------------------- tokenizer

TOKEN = re.compile(
    r"""
    (?P<ws>\s+)
  | (?P<blockcomment>%\{.*?%\})
  | (?P<comment>%[^\n]*)
  | (?P<string>"(?:\\.|[^"\\])*")
  | (?P<scheme>\#)
  | (?P<simstart><<)
  | (?P<simend>>>)
  | (?P<voicesep>\\\\)
  | (?P<command>\\[a-zA-Z]+|\\[()<>!])
  | (?P<fraction>\d+/\d+)
  | (?P<number>\d+)
  | (?P<word>[a-zA-Z]+)
  | (?P<sym>[{}<>'\,.~()\[\]|=*!?:^_\-+])
  | (?P<other>\S)
""",
    re.X | re.S,
)


def tokenize(text):
    out = []
    i = 0
    while i < len(text):
        m = TOKEN.match(text, i)
        if not m:
            raise SyntaxError(f"cannot read {text[i:i + 30]!r}")
        kind = m.lastgroup
        if kind == "scheme":
            j = skip_scheme(text, m.end())
            out.append(("scheme", text[i:j]))
            i = j
            continue
        if kind not in ("ws", "comment", "blockcomment"):
            out.append((kind, m.group()))
        i = m.end()
    return out


def skip_scheme(text, i):
    """End of a Scheme expression starting at text[i] (after '#')."""
    while i < len(text) and text[i] in "'`#":
        i += 1
    if i < len(text) and text[i] == "(":
        depth = 0
        while i < len(text):
            c = text[i]
            if c == '"':
                i = text.index('"', i + 1) + 1
                continue
            if c == "(":
                depth += 1
            elif c == ")":
                depth -= 1
                if depth == 0:
                    return i + 1
            i += 1
        raise SyntaxError("unbalanced Scheme expression")
    if i < len(text) and text[i] == '"':
        return text.index('"', i + 1) + 1
    while i < len(text) and not text[i].isspace() and text[i] not in "{}()":
        i += 1
    return i


# ---------------------------------------------------------------- reader

NOTE_RE = re.compile(r"^([a-g])(isis|eses|ses|is|es|s)?$")
STEP = {"c": 0, "d": 1, "e": 2, "f": 3, "g": 4, "a": 5, "b": 6}
SEMI = [0, 2, 4, 5, 7, 9, 11]
ALTER = {None: 0, "is": 1, "isis": 2, "es": -1, "s": -1, "eses": -2, "ses": -2}

# Commands that take no argument, or whose effect we ignore.
ZERO_ARG = {
    "stemUp", "stemDown", "stemNeutral", "voiceOne", "voiceTwo", "voiceThree",
    "voiceFour", "oneVoice", "break", "pageBreak", "noBreak",
    "slurUp", "slurDown", "slurNeutral", "tieUp", "tieDown",
    "tieNeutral", "dynamicUp", "dynamicDown", "dynamicNeutral", "default",
    "numericTimeSignature", "cadenzaOn", "cadenzaOff", "arpeggio",
    "sustainOn", "sustainOff", "laissezVibrer", "breathe", "startTrillSpan",
    "stopTrillSpan", "phrasingSlurUp", "phrasingSlurDown", "textLengthOn",
    "textLengthOff", "hideNotes", "unHideNotes", "shiftOn", "shiftOff",
    "textSpannerDown", "textSpannerUp", "textSpannerNeutral",
    "startTextSpan", "stopTextSpan", "phrasingSlurNeutral", "tieDotted",
    "tieSolid", "slurDotted", "slurSolid", "stemBoth",
}
ORNAMENTS = {"mordent", "prall", "trill", "turn", "prallprall", "prallmordent",
             "upprall", "downprall", "reverseturn", "lineprall", "prallup", "pralldown"}
ARTICULATIONS = {"staccato", "staccatissimo", "tenuto", "accent", "marcato",
                 "portato", "espressivo", "fermata", "shortfermata", "longfermata",
                 "upbow", "downbow", "open", "stopped", "thumb", "flageolet"}
DYNAMICS = {"ppp", "pp", "p", "mp", "mf", "f", "ff", "fff", "sf", "sfz", "fp",
            "rfz", "cresc", "decresc", "dim", "endcresc", "enddim", "sp", "spp"}


class Reader:
    """Interprets one music expression into timed notes and repeat structure."""

    def __init__(self, tokens, variables):
        self.toks = tokens
        self.pos = 0
        self.vars = variables
        self.notes = []  # dict(t, dur, pitch, tie, fingering, staccato, no_beam)
        self.manual_beams = []  # (start_t, end_t, staff) from explicit [ ... ]
        self.repeats = []  # (start, body_len, [alt lens], count)
        self.times = []  # (t, n, d)
        self.key = None  # (tonic pitch class name, mode)
        self.keys = []  # (t, (tonic, mode))
        self.partials = []  # (t, length): the bar that is open at t ends at t + length
        self.staff = None  # set by \change Staff: the staff the notes are written on
        self.clef = None
        self.clefs = []  # (t, clef_name)
        self.graces_dropped = 0
        self.ornaments_dropped = 0
        self.last_dur = F(1, 4)
        self.rel = None  # current relative reference (position, alter) or None
        self.scale = F(1)
        self.grace = 0
        self.auto_beam = True
        self._beam_start = None  # (t, staff) of an open [ in the current voice

    # token helpers
    def peek(self, k=0):
        i = self.pos + k
        return self.toks[i] if i < len(self.toks) else (None, None)

    def take(self):
        t = self.peek()
        self.pos += 1
        return t

    def expect(self, value):
        k, v = self.take()
        if v != value:
            raise SyntaxError(f"expected {value!r}, got {v!r} near token {self.pos}")

    # music expressions; each returns its length (whole notes)
    def music(self, t):
        kind, val = self.peek()
        if val == "{":
            self.take()
            start = t
            while self.peek()[1] != "}":
                if self.peek()[0] is None:
                    raise SyntaxError("unterminated {")
                t += self.element(t)
            self.take()
            return t - start
        if kind == "simstart":
            return self.simultaneous(t)
        return self.element(t)

    def simultaneous(self, t):
        self.expect("<<")
        longest = F(0)
        staff = self.staff  # each voice starts on the staff it is entered from
        auto_beam = self.auto_beam
        beam_start = self._beam_start
        while self.peek()[0] != "simend":
            self.staff = staff
            self.auto_beam = auto_beam
            self._beam_start = None
            if self.peek()[0] == "voicesep":
                self.take()
                continue
            # A branch is either a braced/command expression, or loose elements
            # up to the next separator.
            if self.peek()[1] == "{" or self.peek()[0] in ("command", "simstart"):
                longest = max(longest, self.music(t))
            else:
                length = F(0)
                while self.peek()[0] not in ("voicesep", "simend"):
                    length += self.element(t + length)
                longest = max(longest, length)
        self.take()
        self.staff = staff
        self.auto_beam = auto_beam
        self._beam_start = beam_start
        return longest

    def element(self, t):
        kind, val = self.peek()
        if val == "{" or kind == "simstart":
            return self.music(t)
        if kind == "command":
            return self.command(t)
        if kind == "word":
            if val in ("r", "s", "R"):
                self.take()
                dur = self.duration()[0]
                self.post_event([self.rest_marker(t)])
                return dur
            if val == "q":
                raise SyntaxError("chord repetition (q) is not supported")
            if NOTE_RE.match(val):
                return self.note(t)
            raise SyntaxError(f"unexpected word {val!r}")
        if val == "<":
            return self.chord(t)
        if val in ("|", "~", "(", ")", "[", "]") or kind in ("string", "scheme"):
            self.take()
            if val == "~":
                self.tie_last()
            elif val == "[":
                self.start_beam(self.last_chord())
            elif val == "]":
                self.end_beam(self.last_chord())
            return F(0)
        if val in ("-", "^", "_"):
            self.post_event(self.notes[-1:] if self.notes else [])
            return F(0)
        raise SyntaxError(f"unexpected {val!r} at token {self.pos}")

    def command(self, t):
        _, val = self.take()
        name = val[1:]
        if name in ("relative",):
            ref = None
            if self.peek()[0] == "word" and NOTE_RE.match(self.peek()[1]):
                ref = self.pitch(absolute=True)
            saved = self.rel
            self.rel = ref if ref is not None else (3 * 7 + STEP["f"], 0)
            length = self.music(t)
            self.rel = saved
            return length
        if name == "absolute":
            saved = self.rel
            self.rel = None
            length = self.music(t)
            self.rel = saved
            return length
        if name in ("repeat",):
            kind = self.take()[1].strip('"')
            count = int(self.take()[1])
            start = t
            if kind == "unfold":
                body_pos = self.pos
                total = F(0)
                end_pos = body_pos
                for _ in range(count):
                    self.pos = body_pos
                    total += self.music(t + total)
                    end_pos = self.pos
                self.pos = end_pos
                return total
            body = self.music(t)
            alts = []
            if self.peek()[1] == "\\alternative":
                self.take()
                self.expect("{")
                tt = t + body
                while self.peek()[1] != "}":
                    a = self.music(tt)
                    alts.append(a)
                    tt += a
                self.take()
            if kind == "volta":
                self.repeats.append((start, body, alts, count))
                return body + sum(alts, F(0))
            raise SyntaxError(f"\\repeat {kind} is not supported")
        if name in ("times", "tuplet"):
            frac = F(self.take()[1])
            if name == "tuplet":
                frac = 1 / frac
            saved = self.scale
            self.scale *= frac
            length = self.music(t)
            self.scale = saved
            return length
        if name in ("grace", "acciaccatura", "appoggiatura", "slashedGrace"):
            before = len(self.notes)
            self.grace += 1
            self.music(t)
            self.grace -= 1
            self.graces_dropped += len(self.notes) - before
            del self.notes[before:]
            return F(0)
        if name in ("context", "new"):
            self.take()  # context type
            if self.peek()[1] == "=":
                self.take()
                self.take()
            if self.peek()[1] == "\\with":
                self.take()
                self.skip_block()
            return self.music(t)
        if name == "applyMusic":
            self.take()  # scheme function
            return self.music(t)
        if name == "time":
            n, d = self.take()[1].split("/")
            self.times.append((t, int(n), int(d)))
            return F(0)
        if name == "key":
            tonic = self.take()[1]
            mode = self.take()[1][1:]
            if self.key is None:
                self.key = (tonic, mode)
            self.keys.append((t, (tonic, mode)))
            return F(0)
        if name == "partial":
            # Like a note, \partial sets the length of the notes after it.
            length = self.duration()[0]
            self.partials.append((t, length))
            return F(0)
        if name == "change":
            # \change Staff = "lower": the notes that follow are written on
            # that staff, and played by its hand.
            self.take()
            self.expect("=")
            self.staff = self.take()[1].strip('"')
            return F(0)
        if name == "clef":
            c = self.take()[1].strip('"')
            if self.clef is None:
                self.clef = c
            self.clefs.append((t, c))
            return F(0)
        if name in ("override", "set", "once"):
            if name == "once":
                return self.command(t) if self.peek()[0] == "command" else F(0)
            while self.peek()[1] != "=":
                self.take()
            self.take()
            self.take()  # value
            return F(0)
        if name in ("revert", "unset"):
            self.take()
            if self.peek()[0] == "scheme":
                self.take()
            return F(0)
        if name in ("ottava", "bar", "mark", "accidentalStyle", "tag", "barNumberCheck"):
            if self.peek()[1] in ("\\markup",):
                self.take()
                self.skip_markup()
            else:
                self.take()
            return F(0)
        if name == "tempo":
            if self.peek()[0] == "string":
                self.take()
            elif self.peek()[1] == "\\markup":
                self.take()
                self.skip_markup()
            if self.peek()[0] == "number":
                saved = self.last_dur  # the beat unit is not a note length
                self.duration()
                self.last_dur = saved
                self.expect("=")
                self.take()
                if self.peek()[1] == "-":
                    self.take()
                    self.take()
            return F(0)
        if name == "markup":
            self.skip_markup()
            return F(0)
        if name in ("tweak",):
            self.take()
            self.take()
            return F(0)
        if name == "autoBeamOff":
            self.auto_beam = False
            return F(0)
        if name == "autoBeamOn":
            self.auto_beam = True
            return F(0)
        if name == "noBeam":
            if not self.grace:
                for n in self.last_chord():
                    n["no_beam"] = True
            return F(0)
        if name in ZERO_ARG or name in DYNAMICS or name in ORNAMENTS or name in ARTICULATIONS:
            if name in ORNAMENTS:
                self.ornaments_dropped += 1
            if name in ("staccato", "staccatissimo") and self.notes:
                self.notes[-1]["staccato"] = True
            return F(0)
        if val in ("\\(", "\\)", "\\<", "\\>", "\\!"):
            return F(0)
        if name in self.vars:
            return self.music_from(self.vars[name], t)
        raise SyntaxError(f"unsupported command {val}")

    def music_from(self, tokens, t):
        saved = (self.toks, self.pos)
        self.toks, self.pos = tokens, 0
        length = self.music(t)
        self.toks, self.pos = saved
        return length

    def skip_block(self):
        self.expect("{")
        depth = 1
        while depth:
            v = self.take()[1]
            if v == "{":
                depth += 1
            elif v == "}":
                depth -= 1

    def skip_markup(self):
        while self.peek()[0] == "command" and self.peek()[1] != "\\markup":
            self.take()
            if self.peek()[0] == "scheme":
                self.take()
        if self.peek()[1] == "{":
            self.skip_block()
        else:
            self.take()

    # pitches and durations
    def pitch(self, absolute=False):
        _, word = self.take()
        m = NOTE_RE.match(word)
        step = STEP[m.group(1)]
        suffix = m.group(2)
        if suffix == "s" and m.group(1) not in "ae":
            raise SyntaxError(f"bad note name {word}")
        alter = ALTER[suffix]
        marks = 0
        while self.peek()[1] in ("'", ","):
            marks += 1 if self.take()[1] == "'" else -1
        while self.peek()[1] in ("!", "?"):
            self.take()
        if absolute or self.rel is None:
            pos = 3 * 7 + step + 7 * marks
        else:
            ref = self.rel[0]
            up = (step - ref % 7) % 7
            pos = ref + up if up <= 3 else ref - (7 - up)
            pos += 7 * marks
        if self.peek()[1] == "=":  # octave check: c=''
            self.take()
            while self.peek()[1] in ("'", ","):
                self.take()
        if not absolute and self.rel is not None:
            self.rel = (pos, alter)
        return (pos, alter)

    @staticmethod
    def spelled(p):
        """(step, alter, octave) as the source writes the note: a B flat
        stays a B flat, never an A sharp."""
        pos, alter = p
        octave, step = divmod(pos, 7)
        return STEP_NAMES[step], alter, octave

    @staticmethod
    def midi(p):
        pos, alter = p
        octave, step = divmod(pos, 7)
        return (octave + 1) * 12 + SEMI[step] + alter

    def duration(self):
        """Parse an optional duration; returns (scaled length, explicit?)."""
        if self.peek()[0] == "number" or self.peek()[1] == "\\breve":
            v = self.take()[1]
            base = F(2) if v == "\\breve" else F(1, int(v))
            d = base
            add = base
            while self.peek()[1] == ".":
                self.take()
                add /= 2
                d += add
            while self.peek()[1] == "*":
                self.take()
                d *= F(self.take()[1])
            self.last_dur = d
        return self.last_dur * self.scale, True

    def post_event(self, targets):
        """Fingering, articulation, slur, beam and text after a note or chord."""
        while True:
            kind, val = self.peek()
            if val in ("-", "^", "_"):
                self.take()
                k2, v2 = self.peek()
                if k2 == "number":
                    self.take()
                    for n in targets:
                        n.setdefault("fingering", v2)
                elif v2 in (".", "|"):  # -| is staccatissimo
                    self.take()
                    for n in targets:
                        n["staccato"] = True
                elif v2 in (">", "^", "_", "-", "+", "!", "[", "]", "(", ")"):
                    self.take()
                    if v2 == "[":
                        self.start_beam(targets)
                    elif v2 == "]":
                        self.end_beam(targets)
                elif k2 == "string":
                    self.take()
                elif v2 == "\\markup":
                    self.take()
                    self.skip_markup()
                elif k2 == "command":
                    self.take()
                    name = v2[1:]
                    if name in ORNAMENTS:
                        self.ornaments_dropped += 1
                    if name in ("staccato", "staccatissimo"):
                        for n in targets:
                            n["staccato"] = True
                else:
                    raise SyntaxError(f"unexpected {v2!r} after {val}")
            elif val in ("(", ")", "[", "]") or val in ("\\(", "\\)", "\\<", "\\>", "\\!"):
                self.take()
                if val == "[":
                    self.start_beam(targets)
                elif val == "]":
                    self.end_beam(targets)
            elif val == "~":
                self.take()
                for n in targets:
                    n["tie"] = True
            elif kind == "command" and val == "\\noBeam":
                self.take()
                if not self.grace:
                    for n in targets:
                        n["no_beam"] = True
            elif kind == "command" and (
                val[1:] in ORNAMENTS or val[1:] in ARTICULATIONS or val[1:] in DYNAMICS
            ):
                self.take()
                if val[1:] in ORNAMENTS:
                    self.ornaments_dropped += 1
                if val[1:] in ("staccato", "staccatissimo"):
                    for n in targets:
                        n["staccato"] = True
            else:
                return

    def start_beam(self, targets):
        if self.grace or not targets:
            return
        self._beam_start = (targets[0]["t"], targets[0]["staff"])
        for n in targets:
            n["no_beam"] = False

    def end_beam(self, targets):
        if self.grace or self._beam_start is None:
            return
        start_t, start_staff = self._beam_start
        self._beam_start = None
        if not targets:
            return
        end_t, end_staff = targets[0]["t"], targets[0]["staff"]
        if start_staff == end_staff and end_t > start_t:
            self.manual_beams.append((start_t, end_t, start_staff))

    def rest_marker(self, t):
        """Stands for a rest in post_event: a beam can start or end on it,
        and nothing else it is given (fingering, \\noBeam) lands on a note."""
        return dict(t=t, staff=self.staff)

    def note(self, t):
        p = self.pitch()
        dur, _ = self.duration()
        if self.peek()[1] == "\\rest":
            self.take()
            self.post_event([self.rest_marker(t)])
            return dur
        no_beam = not self.auto_beam and self._beam_start is None
        n = dict(t=t, dur=dur, pitch=self.midi(p), spelled=self.spelled(p), tie=False, staff=self.staff, no_beam=no_beam)
        self.notes.append(n)
        self.post_event([n])
        return dur

    def chord(self, t):
        self.expect("<")
        members = []
        first = None
        no_beam = not self.auto_beam and self._beam_start is None
        while self.peek()[1] != ">":
            p = self.pitch()
            if first is None:
                first = p
            n = dict(t=t, dur=None, pitch=self.midi(p), spelled=self.spelled(p), tie=False, staff=self.staff, no_beam=no_beam)
            members.append(n)
            self.post_event([n])
        self.take()
        if first is not None and self.rel is not None:
            self.rel = first
        dur, _ = self.duration()
        for n in members:
            n["dur"] = dur
        self.notes.extend(members)
        self.post_event(members)
        return dur

    def last_chord(self):
        if not self.notes:
            return []
        t = self.notes[-1]["t"]
        return [n for n in self.notes if n["t"] == t]

    def tie_last(self):
        for n in self.last_chord():
            n["tie"] = True


def read_variables(text):
    """Top-level `name = <music>` assignments, as token lists."""
    toks = tokenize(text)
    out = {}
    i = 0
    while i < len(toks):
        kind, val = toks[i]
        if kind == "word" and i + 1 < len(toks) and toks[i + 1][1] == "=":
            j = i + 2
            # the expression: optional commands then a balanced { } or << >>
            start = j
            depth = 0
            while j < len(toks):
                v = toks[j][1]
                if v in ("{", "<<"):
                    depth += 1
                elif v in ("}", ">>"):
                    depth -= 1
                    if depth == 0:
                        j += 1
                        break
                elif depth == 0 and toks[j][0] in ("string", "number", "scheme") and j == start:
                    j += 1
                    break
                j += 1
            out[val] = toks[start:j]
            i = j
        else:
            i += 1
    return out


def read_staff(variables, name):
    r = Reader(variables[name], variables)
    length = r.music(F(0))
    notes = merge_ties(r.notes)
    return r, notes, length


def merge_ties(notes):
    notes = sorted(notes, key=lambda n: (n["t"], n["pitch"]))
    out = []
    open_ties = {}
    for n in notes:
        prev = open_ties.pop(n["pitch"], None)
        if prev is not None and prev["t"] + prev["dur"] == n["t"]:
            prev["dur"] += n["dur"]
            if n["tie"]:
                open_ties[n["pitch"]] = prev
            continue
        m = dict(n)
        out.append(m)
        if m["tie"]:
            open_ties[m["pitch"]] = m
    # Two voices striking the same key at once are one key press.
    unique = {}
    for n in out:
        k = (n["t"], n["pitch"])
        if k not in unique or n["dur"] > unique[k]["dur"]:
            unique[k] = n
    return sorted(unique.values(), key=lambda n: (n["t"], n["pitch"]))


# ---------------------------------------------------------------- unfolding


def unfold(notes, repeats, length):
    """Notes in playing order, for comparison with an unfolded rendering."""
    segments = []  # (written start, written end)
    t = F(0)
    for start, body, alts, count in sorted(repeats):
        if start > t:
            segments.append((t, start))
        n = len(alts)
        for p in range(1, count + 1):
            segments.append((start, start + body))
            if n:
                # The first alternative takes the extra passes.
                i = max(0, p - (count - n) - 1)
                a0 = start + body + sum(alts[:i], F(0))
                segments.append((a0, a0 + alts[i]))
        t = start + body + sum(alts, F(0))
    if t < length:
        segments.append((t, length))
    out = []
    shift = F(0)
    for a, b in segments:
        for n in notes:
            if a <= n["t"] < b:
                out.append(dict(n, t=n["t"] - a + shift))
        shift += b - a
    return out


# ---------------------------------------------------------------- MIDI


def read_midi(path):
    """Notes per track: list of (start ticks, end ticks, pitch)."""
    data = Path(path).read_bytes()
    if data[:4] != b"MThd":
        raise ValueError("not a MIDI file")
    _, ntracks, division = struct.unpack(">HHH", data[8:14])
    pos = 14
    tracks = []
    for _ in range(ntracks):
        assert data[pos:pos + 4] == b"MTrk"
        (length,) = struct.unpack(">I", data[pos + 4:pos + 8])
        chunk = data[pos + 8:pos + 8 + length]
        pos += 8 + length
        i = 0
        t = 0
        status = 0
        on = {}
        notes = []

        def varlen():
            nonlocal i
            v = 0
            while True:
                b = chunk[i]
                i += 1
                v = (v << 7) | (b & 0x7F)
                if not b & 0x80:
                    return v

        while i < len(chunk):
            t += varlen()
            b = chunk[i]
            if b == 0xFF:
                i += 2
                n = varlen()
                i += n
                continue
            if b in (0xF0, 0xF7):
                i += 1
                n = varlen()
                i += n
                continue
            if b & 0x80:
                status = b
                i += 1
            kind = status & 0xF0
            nbytes = 1 if kind in (0xC0, 0xD0) else 2
            d = chunk[i:i + nbytes]
            i += nbytes
            if kind == 0x90 and d[1] > 0:
                on.setdefault(d[0], []).append(t)
            elif kind == 0x80 or (kind == 0x90 and d[1] == 0):
                if on.get(d[0]):
                    notes.append((on[d[0]].pop(0), t, d[0]))
        tracks.append(sorted(notes))
    return division, tracks


# ---------------------------------------------------------------- MusicXML

TYPES = [(F(4), "whole"), (F(2), "half"), (F(1), "quarter"), (F(1, 2), "eighth"),
         (F(1, 4), "16th"), (F(1, 8), "32nd"), (F(1, 16), "64th")]
STEP_NAMES = "CDEFGAB"
SHARP_SPELL = [("C", 0), ("C", 1), ("D", 0), ("D", 1), ("E", 0), ("F", 0),
               ("F", 1), ("G", 0), ("G", 1), ("A", 0), ("A", 1), ("B", 0)]
FLAT_SPELL = [("C", 0), ("D", -1), ("D", 0), ("E", -1), ("E", 0), ("F", 0),
              ("G", -1), ("G", 0), ("A", -1), ("A", 0), ("B", -1), ("B", 0)]
MAJOR_FIFTHS = {"c": 0, "g": 1, "d": 2, "a": 3, "e": 4, "b": 5, "fis": 6, "cis": 7,
                "f": -1, "bes": -2, "es": -3, "ees": -3, "as": -4, "aes": -4,
                "des": -5, "ges": -6, "ces": -7}


def key_fifths(key):
    if key is None:
        return 0
    tonic, mode = key
    if mode == "major":
        return MAJOR_FIFTHS[tonic]
    # A minor key has the signature of the major key a minor third above.
    pc = (SEMI[STEP[tonic[0]]] + ALTER[tonic[1:] or None]) % 12
    for name, f in MAJOR_FIFTHS.items():
        p = (SEMI[STEP[name[0]]] + ALTER[name[1:] or None]) % 12
        if p == (pc + 3) % 12 and -7 <= f <= 7:
            return f
    raise ValueError(f"unknown key {key}")


def spell(pitch, fifths):
    """A spelling for a pitch, from the key: only for notes the source does
    not spell."""
    table = SHARP_SPELL if fifths >= 0 else FLAT_SPELL
    step, alter = table[pitch % 12]
    octave = pitch // 12 - 1
    return step, alter, octave


def note_values(d):
    """Split a duration (quarters) into notated values: (type, dots, actual)."""
    out = []
    rest = d
    for tuplet in (F(1), F(2, 3), F(4, 5)):
        out, rest = [], d
        while rest > 0:
            for v, name in TYPES:
                vv = v * tuplet
                if vv <= rest:
                    if vv * F(3, 2) <= rest:
                        out.append((name, 1, vv * F(3, 2), tuplet))
                        rest -= vv * F(3, 2)
                    else:
                        out.append((name, 0, vv, tuplet))
                        rest -= vv
                    break
            else:
                break
        if rest == 0:
            return out
    raise ValueError(f"cannot notate a duration of {d} quarters")


def time_at(times, t):
    """The time signature (beats, beat type) in force at t."""
    current = times[0][1:]
    for tt, n, d in times:
        if tt <= t:
            current = (n, d)
    return current


def barlines(length, times, partials):
    """Bar lines in written time, from the time signatures and \\partial.

    A \\partial at t says the bar open at t ends after the given length,
    as in LilyPond: at the start it makes a pickup bar."""
    partials = dict(partials)
    lines = [F(0)]
    t = F(0)
    while t < length:
        n, d = time_at(times, t)
        end = t + partials[t] if t in partials else t + F(n, d)
        inside = sorted(p for p in partials if t < p < end)
        if inside:
            end = inside[0] + partials[inside[0]]
        t = min(end, length)
        lines.append(t)
    return lines


BEAM_LEVELS = {"eighth": 1, "16th": 2, "32nd": 3, "64th": 4}


def beat_unit(beats, beat_type):
    """Beat length (whole notes) for beam grouping and secondary-beam breaks."""
    if beat_type == 8 and beats % 3 == 0 and beats >= 3:
        return F(3, 8)
    return F(1, beat_type)


def split_by_unit(indices, events, unit, bridge=True):
    """Split a run of event indices along multiples of `unit` in bar time.

    The run's events follow each other without a gap. A note that crosses a
    boundary carries the beam across it (syncopation) with `bridge`, and
    stands alone without."""
    groups = []
    cur = []
    cur_slot = None
    for idx in indices:
        pos = events[idx]["pos"]
        end = events[idx]["end"]
        if bridge:
            if cur and pos % unit == 0:
                groups.append(cur)
                cur = []
            cur.append(idx)
            continue
        slot = int(pos // unit)
        if end > (slot + 1) * unit:
            # Event straddles a beat boundary: isolate it so it breaks the beam.
            if cur:
                groups.append(cur)
                cur = []
                cur_slot = None
            groups.append([idx])
            continue
        if cur_slot != slot:
            if cur:
                groups.append(cur)
            cur = [idx]
            cur_slot = slot
        else:
            cur.append(idx)
    if cur:
        groups.append(cur)
    return groups


def auto_beam_run(run, events, beats, beat_type):
    """Split one contiguous run of auto-beamable notes into beam groups.

    Follows standard piano / LilyPond grouping:
    - 4/4 and 2/4: pure undotted eighths group by half-bar (1/2); runs
      containing shorter or dotted notes split by quarter-note beat (1/4).
    - 3/4: six pure undotted eighths filling the bar group together; otherwise
      split by quarter-note beat (1/4).
    - 6/8 (and other compound meters 3k/8): group by dotted-quarter beat (3/8).
    """
    def all_pure_eighths(idxs):
        return all(
            events[i]["typ"] == "eighth" and events[i]["dots"] == 0 and events[i]["tuplet"] == 1
            for i in idxs
        )

    if (beats, beat_type) in ((4, 4), (2, 4)):
        out = []
        for chunk in split_by_unit(run, events, F(1, 2), bridge=False):
            if all_pure_eighths(chunk):
                out.append(chunk)
            else:
                out.extend(split_by_unit(chunk, events, F(1, 4)))
        return out
    if (beats, beat_type) == (3, 4):
        if events[run[0]]["pos"] == 0 and events[run[-1]]["end"] == F(3, 4) and all_pure_eighths(run):
            return [run]
        return split_by_unit(run, events, F(1, 4))
    return split_by_unit(run, events, beat_unit(beats, beat_type))


def compute_beams(events, beats, beat_type, manual_beams):
    """Return a dict mapping event index -> list of (level, kind) MusicXML beams."""
    by_p0 = {e["p0"]: i for i, e in enumerate(events)}
    groups = []
    claimed = set()

    # 1. Explicit [ ... ] beams from the LilyPond source.
    for start_t, end_t in sorted(set(manual_beams)):
        if start_t not in by_p0 or end_t not in by_p0:
            continue
        i0, i1 = by_p0[start_t], by_p0[end_t]
        if i0 >= i1 or any(j in claimed for j in range(i0, i1 + 1)):
            continue
        if not all(events[j]["level"] >= 1 or events[j]["is_rest"] for j in range(i0, i1 + 1)):
            continue
        span = list(range(i0, i1 + 1))
        groups.append(span)
        claimed.update(span)

    # 2. Auto-beam remaining contiguous runs of beamable notes.
    run = []
    for i, e in enumerate(events):
        if i not in claimed and e["level"] >= 1 and not e["no_beam"]:
            run.append(i)
        else:
            if run:
                groups.extend(auto_beam_run(run, events, beats, beat_type))
                run = []
    if run:
        groups.extend(auto_beam_run(run, events, beats, beat_type))

    # 3. Assign primary and secondary beam tags (including hooks) per group.
    sub_unit = beat_unit(beats, beat_type)
    beams = {}
    for group in groups:
        note_idxs = [i for i in group if not events[i]["is_rest"]]
        if len(note_idxs) < 2:
            continue
        m = len(note_idxs)
        rest_after = [
            any(events[j]["is_rest"] for j in range(note_idxs[p] + 1, note_idxs[p + 1]))
            for p in range(m - 1)
        ]

        def can_connect(p, level):
            a, b = events[note_idxs[p]], events[note_idxs[p + 1]]
            if a["level"] < level or b["level"] < level or rest_after[p]:
                return False
            return int(a["pos"] // sub_unit) == int(b["pos"] // sub_unit)

        for p, idx in enumerate(note_idxs):
            lvl = events[idx]["level"]
            tags = [(1, "begin" if p == 0 else "end" if p == m - 1 else "continue")]
            for k in range(2, lvl + 1):
                left = p > 0 and can_connect(p - 1, k)
                right = p < m - 1 and can_connect(p, k)
                if left and right:
                    val = "continue"
                elif right:
                    val = "begin"
                elif left:
                    val = "end"
                elif p == 0:
                    val = "forward hook"
                elif p == m - 1:
                    val = "backward hook"
                else:
                    parent = F(1, 2 ** (k + 1))
                    pos, end = events[idx]["pos"], events[idx]["end"]
                    if pos % parent == 0 and end % parent != 0:
                        val = "forward hook"
                    elif end % parent == 0 and pos % parent != 0:
                        val = "backward hook"
                    elif events[note_idxs[p - 1]]["level"] > events[note_idxs[p + 1]]["level"]:
                        val = "backward hook"
                    elif events[note_idxs[p + 1]]["level"] > events[note_idxs[p - 1]]["level"]:
                        val = "forward hook"
                    else:
                        val = "backward hook"
                tags.append((k, val))
            beams[idx] = tags
    return beams


def build_musicxml(piece, staves, repeats, length, meta):
    """staves: [(hand label, notes, clef)], times in whole notes."""
    times = meta["times"]
    partials = dict(meta["partials"])
    staff_manual_beams = meta.get("manual_beams") or [[] for _ in staves]
    staff_clefs = meta.get("clefs") or [[] for _ in staves]
    cur_clefs = [clef_signs(s[2]) for s in staves]
    # Deduplicate clef events per timestamp (last one at a given t wins).
    clef_events = []
    for clist in staff_clefs:
        by_t = {}
        for ct, cname in clist:
            by_t[ct] = clef_signs(cname)
        clef_events.append(sorted(by_t.items()))
    # Measure boundaries in written time: the bar lines, and repeat signs
    # that fall inside a bar, which split it in two.
    grid = barlines(length, times, meta["partials"])
    bounds = set(grid)
    for start, body, alts, _ in repeats:
        edges = [start, start + body]
        acc = start + body
        for a in alts:
            acc += a
            edges.append(acc)
        bounds.update(edges)
    bounds = sorted(bounds)
    on_grid = set(grid)
    nmeasures = len(bounds) - 1
    # Repeat barlines and endings per measure.
    forward = set()
    backward = {}
    endings = {}  # measure -> (numbers, start?, stop kind)
    m_of = {b: i for i, b in enumerate(bounds)}
    for start, body, alts, count in repeats:
        forward.add(m_of[start])
        n = len(alts)
        if n == 0:
            backward[m_of[start + body] - 1] = count
            continue
        acc = start + body
        for i, a in enumerate(alts):
            first, last = m_of[acc], m_of[acc + a] - 1
            nums = list(range(1, count - n + 2)) if i == 0 else [count - n + 1 + i]
            final = i == n - 1
            endings[first] = endings.get(first, {})
            endings[first]["start"] = nums
            endings.setdefault(last, {})["stop"] = (nums, "discontinue" if final else "stop")
            if not final:
                backward[last] = count
            acc += a

    # Divisions per quarter.
    denoms = [1]
    for _, notes, _ in staves:
        for n in notes:
            denoms += [(n["t"] * 4).denominator, (n["dur"] * 4).denominator]
    denoms += [(b * 4).denominator for b in bounds]
    divisions = 1
    for d in denoms:
        divisions = divisions * d // math.gcd(divisions, d)
    divisions = max(divisions, 4)
    while divisions % 4:  # keep dotted sixteenths exact
        divisions *= 2

    fifths = key_fifths(meta["key"])
    keys = meta.get("keys") or [(F(0), meta["key"])]

    def fifths_at(t):
        cur = keys[0][1]
        for kt, kv in keys:
            if kt <= t:
                cur = kv
        return key_fifths(cur)

    def dur_div(q):
        v = q * divisions
        assert v.denominator == 1, (q, divisions)
        return int(v)

    def measure_offset(a, beats, beat_type):
        full = F(beats, beat_type)
        if a in partials:
            return full - partials[a]
        if a in on_grid:
            return F(0)
        prev = max(g for g in grid if g <= a)
        prev_off = full - partials[prev] if prev in partials else F(0)
        return prev_off + (a - prev)

    def staff_measure(notes, staff, m, beats, beat_type, manual_beams, pending_clefs):
        a, b = bounds[m], bounds[m + 1]
        bar_off = measure_offset(a, beats, beat_type)
        cuts = {a, b}
        for n in notes:
            e = n["t"] + n["dur"]
            if n["t"] < b and e > a:
                cuts.add(max(n["t"], a))
                cuts.add(min(e, b))
        cuts = sorted(cuts)
        events = []
        for s0, s1 in zip(cuts, cuts[1:]):
            sounding = sorted(
                (n for n in notes if n["t"] < s1 and n["t"] + n["dur"] > s0),
                key=lambda n: n["pitch"],
            )
            q = (s1 - s0) * 4
            pieces = note_values(q)
            offset = F(0)
            for typ, dots, val, tuplet in pieces:
                p0 = s0 + offset / 4
                p1 = p0 + val / 4
                offset += val
                starting = [n for n in sounding if n["t"] == p0]
                no_beam = bool(starting) and all(n.get("no_beam") for n in starting)
                events.append(dict(
                    p0=p0, p1=p1, pos=bar_off + (p0 - a), end=bar_off + (p1 - a),
                    typ=typ, dots=dots, val=val, tuplet=tuplet, sounding=sounding,
                    is_rest=not sounding,
                    level=BEAM_LEVELS.get(typ, 0) if sounding else 0,
                    no_beam=no_beam,
                ))
        beams = compute_beams(events, beats, beat_type, manual_beams)
        in_bar = [(ct, cs) for ct, cs in pending_clefs if a <= ct < b and (m > 0 or ct > 0)]
        ci_clef = 0
        xml = []
        for idx, ev in enumerate(events):
            p0, p1 = ev["p0"], ev["p1"]
            while ci_clef < len(in_bar) and in_bar[ci_clef][0] <= p0:
                new_clef = in_bar[ci_clef][1]
                ci_clef += 1
                if new_clef != cur_clefs[staff - 1]:
                    cur_clefs[staff - 1] = new_clef
                    xml.append(
                        f'<attributes><clef number="{staff}"><sign>{new_clef[0]}</sign>'
                        f'<line>{new_clef[1]}</line></clef></attributes>'
                    )
            typ, dots, val, tuplet = ev["typ"], ev["dots"], ev["val"], ev["tuplet"]
            sounding = ev["sounding"]
            if not sounding:
                xml.append(note_xml(None, val, typ, dots, tuplet, staff, False, False, None, False, dur_div))
                continue
            ev_beams = beams.get(idx)
            for ci, n in enumerate(sounding):
                starts = n["t"] == p0
                tie_stop = n["t"] < p0
                tie_start = n["t"] + n["dur"] > p1
                xml.append(note_xml(
                    n.get("spelled") or spell(n["pitch"], fifths), val, typ, dots, tuplet, staff,
                    tie_start, tie_stop, n.get("fingering") if starts else None,
                    n.get("staccato") and starts, dur_div, chord=ci > 0,
                    beams=ev_beams if ci == 0 else None,
                ))
        return xml, dur_div((b - a) * 4)

    # Bar numbers. A pickup bar is 0. The part of a bar after a repeat sign
    # inside it keeps the bar's number with a letter: bar 8 then 8a.
    labels = []
    number = 0 if bounds[1] - bounds[0] < F(*time_at(times, F(0))) else 1
    for m in range(nmeasures):
        if m > 0 and bounds[m] not in on_grid:
            base = labels[-1].rstrip("abcdefgh")
            suffix = labels[-1][len(base):]
            labels.append(base + ("a" if not suffix else chr(ord(suffix) + 1)))
            continue
        if m > 0:
            number += 1
        labels.append(str(number))

    title = piece["title"]
    rights = f"{piece['licence']}. {piece['credit']}"
    out = ['<?xml version="1.0" encoding="UTF-8"?>',
           '<!DOCTYPE score-partwise PUBLIC "-//Recordare//DTD MusicXML 4.0 Partwise//EN" "http://www.musicxml.org/dtds/partwise.dtd">',
           '<score-partwise version="4.0">',
           f"  <work><work-title>{esc(title)}</work-title></work>",
           "  <identification>",
           f'    <creator type="composer">{esc(piece["composer"])}</creator>',
           f"    <rights>{esc(rights)}</rights>",
           "    <encoding><software>piano-practice repertoire/build.py</software></encoding>",
           f"    <source>{esc(piece['source_url'])}</source>",
           "  </identification>",
           '  <part-list><score-part id="P1"><part-name>Piano</part-name></score-part></part-list>',
           '  <part id="P1">']
    for m in range(nmeasures):
        beats, beat_type = time_at(times, bounds[m])
        implicit = bounds[m + 1] - bounds[m] != F(beats, beat_type)
        attrs = ' implicit="yes"' if implicit else ""
        out.append(f'    <measure number="{labels[m]}"{attrs}>')
        left = []
        if m in forward:
            left.append('<repeat direction="forward"/>')
        e = endings.get(m, {})
        if "start" in e:
            nums = ", ".join(map(str, e["start"]))
            left.append(f'<ending number="{nums}" type="start">{nums}.</ending>')
        if left:
            out.append('      <barline location="left">' + "".join(left) + "</barline>")
        if m == 0:
            clefs = "".join(
                f'<clef number="{i + 1}"><sign>{c[0]}</sign><line>{c[1]}</line></clef>'
                for i, c in enumerate(cur_clefs)
            )
            out.append(
                f"      <attributes><divisions>{divisions}</divisions><key><fifths>{fifths}</fifths></key>"
                f"<time><beats>{beats}</beats><beat-type>{beat_type}</beat-type></time>"
                f"<staves>{len(staves)}</staves>{clefs}</attributes>"
            )
            out.append(
                f'      <direction placement="above"><direction-type><metronome><beat-unit>quarter</beat-unit>'
                f'<per-minute>{piece["tempo"]}</per-minute></metronome></direction-type><sound tempo="{piece["tempo"]}"/></direction>'
            )
        elif (beats, beat_type) != time_at(times, bounds[m - 1]) or fifths_at(bounds[m]) != fifths_at(bounds[m - 1]):
            parts = []
            if fifths_at(bounds[m]) != fifths_at(bounds[m - 1]):
                parts.append(f"<key><fifths>{fifths_at(bounds[m])}</fifths></key>")
            if (beats, beat_type) != time_at(times, bounds[m - 1]):
                parts.append(f"<time><beats>{beats}</beats><beat-type>{beat_type}</beat-type></time>")
            out.append("      <attributes>" + "".join(parts) + "</attributes>")
        for si, (_, notes, _) in enumerate(staves):
            xml, mlen = staff_measure(notes, si + 1, m, beats, beat_type, staff_manual_beams[si], clef_events[si])
            if si > 0:
                out.append(f"      <backup><duration>{mlen}</duration></backup>")
            out.extend("      " + x for x in xml)
        right = []
        if "stop" in e:
            nums, kind = e["stop"]
            right.append(f'<ending number="{", ".join(map(str, nums))}" type="{kind}"/>')
        if m in backward:
            count = backward[m]
            right.append(f'<repeat direction="backward" times="{count}"/>')
        if m == nmeasures - 1:
            right.insert(0, "<bar-style>light-heavy</bar-style>")
        elif m in backward:
            right.insert(0, "<bar-style>light-heavy</bar-style>")
        if right:
            out.append('      <barline location="right">' + "".join(right) + "</barline>")
        out.append("    </measure>")
    out += ["  </part>", "</score-partwise>", ""]
    return "\n".join(out)


def clef_signs(clef):
    return {
        "treble": ("G", 2), "G": ("G", 2), "G2": ("G", 2),
        "bass": ("F", 4), "F": ("F", 4), "F4": ("F", 4),
        "alto": ("C", 3), "C": ("C", 3),
    }.get(clef or "treble", ("G", 2))


def esc(s):
    return s.replace("&", "&amp;").replace("<", "&lt;").replace(">", "&gt;")


def note_xml(sp, val, typ, dots, tuplet, staff, tie_start, tie_stop, fingering, staccato, dur_div, chord=False, beams=None):
    parts = ["<note>"]
    if chord:
        parts.append("<chord/>")
    if sp is None:
        parts.append("<rest/>")
    else:
        step, alter, octave = sp
        parts.append(f"<pitch><step>{step}</step>" + (f"<alter>{alter}</alter>" if alter else "") + f"<octave>{octave}</octave></pitch>")
    parts.append(f"<duration>{dur_div(val)}</duration>")
    if tie_stop:
        parts.append('<tie type="stop"/>')
    if tie_start:
        parts.append('<tie type="start"/>')
    parts.append(f"<voice>1</voice><type>{typ}</type>" + "<dot/>" * dots)
    if tuplet != 1:
        parts.append(
            f"<time-modification><actual-notes>{tuplet.denominator}</actual-notes>"
            f"<normal-notes>{tuplet.numerator}</normal-notes></time-modification>"
        )
    parts.append(f"<staff>{staff}</staff>")
    if beams and not chord:
        for num, kind in beams:
            parts.append(f'<beam number="{num}">{kind}</beam>')
    nots = []
    if tie_stop:
        nots.append('<tied type="stop"/>')
    if tie_start:
        nots.append('<tied type="start"/>')
    if staccato:
        nots.append("<articulations><staccato/></articulations>")
    if fingering:
        nots.append(f"<technical><fingering>{fingering}</fingering></technical>")
    if nots:
        parts.append("<notations>" + "".join(nots) + "</notations>")
    parts.append("</note>")
    return "".join(parts)


# ---------------------------------------------------------------- per piece


def to_staves(staves, readers, names):
    """Notes and manual beams written on the other staff with \\change Staff
    go to that hand: per staff, its notes and its (start, end) beams."""
    moved = [[], []]
    moved_beams = [[], []]
    for i, ((_, notes, _), r) in enumerate(zip(staves, readers)):
        for n in notes:
            k = names.index(n["staff"]) if n.get("staff") is not None else i
            moved[k].append(n)
        for start_t, end_t, staff_name in r.manual_beams:
            k = names.index(staff_name) if staff_name is not None else i
            moved_beams[k].append((start_t, end_t))
    return moved, moved_beams


def build(piece):
    text = (HERE / "sources" / (piece["id"] + ".ly")).read_text(encoding="utf-8")
    variables = read_variables(text)
    staves = []
    readers = []
    lengths = []
    for hand, var in (("right", piece["staves"][0]), ("left", piece["staves"][1])):
        r, notes, length = read_staff(variables, var)
        staves.append((hand, notes, r.clef))
        readers.append(r)
        lengths.append(length)
    moved, moved_beams = to_staves(staves, readers, piece["staves"])
    # Both hands striking the same key at once is one key press: keep the
    # longer note, or the right hand's.
    unisons = []
    left_at = {(n["t"], n["pitch"]): n for n in moved[1]}
    for n in list(moved[0]):
        m = left_at.get((n["t"], n["pitch"]))
        if m is not None:
            drop = 0 if m["dur"] > n["dur"] else 1
            gone = n if drop == 0 else m
            moved[drop].remove(gone)
            unisons.append((drop, gone))
    staves = [(hand, sorted(ns, key=lambda n: (n["t"], n["pitch"])), clef)
              for (hand, _, clef), ns in zip(staves, moved)]
    r0 = readers[0]
    if lengths[0] != lengths[1]:
        # One staff may leave out a closing rest; the MIDI check below still
        # compares every note.
        if abs(lengths[0] - lengths[1]) > F(1, 4):
            raise ValueError(f"{piece['id']}: staves differ in length ({lengths})")
        lengths = [max(lengths)] * 2
    # Repeats must agree between staves.
    reps = sorted(set(map(lambda x: (x[0], x[1], tuple(x[2]), x[3]), r0.repeats)))
    reps1 = sorted(set(map(lambda x: (x[0], x[1], tuple(x[2]), x[3]), readers[1].repeats)))
    if reps != reps1:
        raise ValueError(f"{piece['id']}: the staves repeat differently: {reps} vs {reps1}")
    reps = [(a, b, list(c), d) for a, b, c, d in reps]
    times = sorted(set(r0.times)) or [(F(0), 4, 4)]
    if set(readers[1].times) - set(times):
        raise ValueError(f"{piece['id']}: the staves change time differently")
    partials = sorted(set(r0.partials) | set(readers[1].partials))
    keys = sorted(set(r0.keys)) or [(F(0), r0.key)]
    meta = dict(
        times=times,
        key=r0.key,
        keys=keys,
        partials=partials,
        manual_beams=moved_beams,
        clefs=[r.clefs for r in readers],
    )
    xml = build_musicxml(piece, staves, reps, lengths[0], meta)
    info = dict(
        graces_dropped=sum(r.graces_dropped for r in readers),
        ornaments_dropped=sum(r.ornaments_dropped for r in readers),
        unisons=unisons,
    )
    return xml, staves, reps, lengths[0], info


def check_against_midi(piece, staves, reps, length, unisons=()):
    """Compare with the MIDI Mutopia rendered from the same source.

    `unisons` are the notes left out because the other hand plays the same
    key at the same time; the MIDI has them. Returns (problems, notes); no
    problems means every note matches."""
    division, tracks = read_midi(HERE / "sources" / (piece["id"] + ".mid"))
    unfolded = piece["midi_unfolded"]
    staves = [(hand, notes + [n for k, n in unisons if k == i], clef)
              for i, (hand, notes, clef) in enumerate(staves)]
    parts = [(hand, unfold(notes, reps, length) if unfolded else notes) for hand, notes, _ in staves]
    other = piece.get("other_parts")
    if other:
        # Duets: Mutopia renders both players into the same two staves, so
        # read the other part too, each unfolded with its own repeats, and
        # expect the union.
        variables = read_variables((HERE / "sources" / (piece["id"] + ".ly")).read_text(encoding="utf-8"))
        merged = []
        for (hand, notes), var in zip(parts, other):
            r, extra, extra_len = read_staff(variables, var)
            merged.append((hand, notes + unfold(extra, r.repeats, extra_len)))
        parts = merged
    tracks = [t for t in tracks if t]
    problems = []
    notes_info = []
    # LilyPond renders a grace note as a very short note that takes its time
    # from the note before. Graces are left out here, so allow for both.
    grace_max = division // 8
    steal_max = division // 4
    for (hand, mine), track in zip(parts, tracks[: len(parts)]):
        want = sorted((int(n["t"] * 4 * division), int((n["t"] + n["dur"]) * 4 * division), n["pitch"]) for n in mine)
        detached = {(int(n["t"] * 4 * division), n["pitch"]) for n in mine if n.get("staccato")}
        have = list(track)
        # Exact matches first, so that short written notes (32nds) are not
        # taken for grace notes.
        left = []
        for w in want:
            if w in have:
                have.remove(w)
            else:
                left.append(w)
        # LilyPond (2.24 at least) shortens a staccato note in the MIDI.
        shortened = 0
        for w in [w for w in left if (w[0], w[2]) in detached]:
            cut = next((h for h in have if h[0] == w[0] and h[2] == w[2] and h[1] < w[1]), None)
            if cut is not None:
                have.remove(cut)
                left.remove(w)
                shortened += 1
        graces = [h for h in have if h[1] - h[0] <= grace_max]
        for g in graces:
            have.remove(g)
        missing = []
        unexplained = 0
        for w in left:
            cut = next((h for h in have if h[0] == w[0] and h[2] == w[2] and 0 < w[1] - h[1] <= steal_max), None)
            if cut is None:
                missing.append(w)
            elif any(cut[1] <= g[0] < w[1] for g in graces):
                # The grace note sounds in the time taken from the note.
                have.remove(cut)
            elif w[1] - cut[1] <= grace_max and unexplained < len(graces):
                # LilyPond sometimes shortens a note near a grace note in
                # another voice by the grace note's length.
                have.remove(cut)
                unexplained += 1
            else:
                missing.append(w)
        if graces:
            notes_info.append(f"{hand} hand: {len(graces)} rendered grace notes ignored")
        if shortened:
            notes_info.append(f"{hand} hand: {shortened} staccato notes shortened in the MIDI")
        if unexplained:
            notes_info.append(f"{hand} hand: {unexplained} notes end a grace note early")
        if missing:
            problems.append(f"{hand} hand: {len(missing)} notes not in the MIDI, first {missing[:3]}")
        if have:
            problems.append(f"{hand} hand: {len(have)} MIDI notes not read, first {have[:3]}")
    return problems, notes_info


def check_import(piano, path, staves, reps, length, xml):
    """Read the MusicXML back with the app's own importer (through `piano
    synth`, which renders every expected note at an exact tempo) and compare
    with what was read from the LilyPond source."""
    import subprocess
    import tempfile

    with tempfile.TemporaryDirectory() as d:
        score = Path(d) / "score.musicxml"
        score.write_text(xml, encoding="utf-8")
        out = Path(d) / "take.json"
        r = subprocess.run([piano, "synth", str(score), "all", "--tempo", "60", "--legato", "1", "-o", str(out)],
                           capture_output=True, text=True)
        if r.returncode:
            return [f"piano synth failed: {r.stderr.strip()}"]
        take = json.loads(out.read_text())
    on = {}
    got = []
    for t_us, b in take["messages"]:
        if b[0] & 0xF0 == 0x90 and b[2] > 0:
            on.setdefault(b[1], []).append(t_us)
        elif b[0] & 0xF0 in (0x80, 0x90):
            got.append((on[b[1]].pop(0), t_us, b[1]))
    want = []
    for hand, notes, _ in staves:
        for n in unfold(notes, reps, length):
            start = 500_000 + round(n["t"] * 4 * 1_000_000)
            end = 500_000 + round((n["t"] * 4 + n["dur"] * 4 * (F(2, 5) if n.get("staccato") else 1)) * 1_000_000)
            want.append((start, end, n["pitch"]))
    want.sort()
    got.sort()
    if want == got:
        return []
    a, b = set(want), set(got)
    return [f"the app's importer disagrees: {len(a - b)} notes missing, {len(b - a)} unexpected, first {sorted(a - b)[:2]} / {sorted(b - a)[:2]}"]


REVISIONS = HERE / "revisions.json"


def sha256(text):
    import hashlib
    return hashlib.sha256(text.encode("utf-8")).hexdigest()


def record_earlier(revisions, piece_id, old):
    """Remember a score's revision before it is rewritten: a player who
    added the piece then keeps it, under the revision they added (see
    `crates/practice/src/repertoire.rs`)."""
    earlier = revisions.setdefault(piece_id, [])
    rev = sha256(old)
    if rev not in earlier:
        earlier.append(rev)


def main():
    check_only = "--check" in sys.argv
    piano = sys.argv[sys.argv.index("--piano") + 1] if "--piano" in sys.argv else None
    library = json.loads((HERE / "library.json").read_text(encoding="utf-8"))
    revisions = json.loads(REVISIONS.read_text(encoding="utf-8"))["earlier"] if REVISIONS.exists() else {}
    ok = True
    for piece in library["pieces"]:
        xml, staves, reps, length, info = build(piece)
        problems, notes_info = check_against_midi(piece, staves, reps, length, info["unisons"])
        target = HERE / "scores" / (piece["id"] + ".musicxml")
        notes = sum(len(s[1]) for s in staves)
        status = "ok"
        if problems:
            ok = False
            status = "MISMATCH"
        elif check_only:
            if not target.exists() or target.read_text(encoding="utf-8") != xml:
                ok = False
                status = "OUT OF DATE"
        else:
            if target.exists():
                old = target.read_text(encoding="utf-8")
                if old != xml:
                    record_earlier(revisions, piece["id"], old)
            target.write_text(xml, encoding="utf-8")
        if piano and not problems:
            problems += check_import(piano, target if not check_only else target, staves, reps, length, xml)
            if problems:
                ok = False
                status = "MISMATCH"
        extra = [f"{n} {w}{'s' if n != 1 else ''} left out" for n, w in
                 ((info["graces_dropped"], "grace note"), (info["ornaments_dropped"], "ornament"),
                  (len(info["unisons"]), "unison between the hands")) if n]
        extra += notes_info
        print(f"{status:<11} {piece['id']:<22} {notes:>4} notes, {len(reps)} repeats{'; ' + ', '.join(extra) if extra else ''}")
        for p in problems:
            print(f"            {p}")
    if not check_only:
        write_revisions(revisions)
    sys.exit(0 if ok else 1)


def write_revisions(revisions):
    doc = {
        "about": "Revisions (SHA-256 of the MusicXML text) of each piece's earlier scores, "
                 "oldest first. Written by build.py when it rewrites a score.",
        "earlier": {k: revisions[k] for k in sorted(revisions)},
    }
    REVISIONS.write_text(json.dumps(doc, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")


if __name__ == "__main__":
    main()
