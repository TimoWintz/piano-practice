#!/usr/bin/env python3
"""Unit tests for repertoire/build.py beaming."""

import json
import sys
import unittest
import xml.etree.ElementTree as ET
from fractions import Fraction as F
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
import build  # noqa: E402


def build_xml_from_ly(upper_body, lower_body="s1", time="4/4", partial=None):
    p = f"\\partial {partial}\n" if partial else ""
    ly = (
        f"upper = \\relative c' {{ \\clef treble \\key c \\major \\time {time} {p} {upper_body} }}\n"
        f"lower = \\relative c {{ \\clef bass \\key c \\major \\time {time} {p} {lower_body} }}\n"
    )
    variables = build.read_variables(ly)
    staves = []
    readers = []
    lengths = []
    for hand, var in (("right", "upper"), ("left", "lower")):
        r, notes, length = build.read_staff(variables, var)
        staves.append((hand, notes, r.clef))
        readers.append(r)
        lengths.append(length)
    moved, manual_beams = build.to_staves(staves, readers, ["upper", "lower"])
    staves = [(hand, sorted(ns, key=lambda n: (n["t"], n["pitch"])), clef)
              for (hand, _, clef), ns in zip(staves, moved)]
    r0 = readers[0]
    times = sorted(set(r0.times)) or [(F(0), 4, 4)]
    partials = sorted(set(r0.partials) | set(readers[1].partials))
    piece = {
        "title": "Test",
        "composer": "Test",
        "licence": "CC0",
        "credit": "Test",
        "source_url": "https://example.com",
        "tempo": 100,
    }
    keys = sorted(set(r0.keys)) or [(F(0), r0.key)]
    meta = dict(
        times=times,
        key=r0.key,
        keys=keys,
        partials=partials,
        manual_beams=manual_beams,
        clefs=[r.clefs for r in readers],
    )
    return build.build_musicxml(piece, staves, [], max(lengths), meta)


def rh_beams(xml, measure_num="1", staff="1"):
    """List of (type+dots, [(level, kind), ...]) for non-chord notes of a staff in a measure."""
    root = ET.fromstring(xml)
    for m in root.findall(".//measure"):
        if m.attrib["number"] != measure_num:
            continue
        out = []
        for n in m.findall("note"):
            if n.findtext("staff", "1") != staff:
                continue
            if n.find("chord") is not None:
                continue
            typ = ("r:" if n.find("rest") is not None else "") + n.findtext("type") + "." * len(n.findall("dot"))
            bs = [(int(b.attrib["number"]), b.text) for b in n.findall("beam")]
            out.append((typ, bs))
        return out
    raise AssertionError(f"measure {measure_num} not found")


class BeamingTests(unittest.TestCase):
    def test_4_4_pure_eighths_group_by_half_bar(self):
        xml = build_xml_from_ly("c8 d e f g a b c", "s1", time="4/4")
        self.assertEqual(
            rh_beams(xml),
            [
                ("eighth", [(1, "begin")]),
                ("eighth", [(1, "continue")]),
                ("eighth", [(1, "continue")]),
                ("eighth", [(1, "end")]),
                ("eighth", [(1, "begin")]),
                ("eighth", [(1, "continue")]),
                ("eighth", [(1, "continue")]),
                ("eighth", [(1, "end")]),
            ],
        )

    def test_4_4_sixteenths_and_hooks_split_by_quarter_beat(self):
        xml = build_xml_from_ly("c8 d16 e f8. g16 a16 b8. c8 d8", "s1", time="4/4")
        self.assertEqual(
            rh_beams(xml),
            [
                ("eighth", [(1, "begin")]),
                ("16th", [(1, "continue"), (2, "begin")]),
                ("16th", [(1, "end"), (2, "end")]),
                ("eighth.", [(1, "begin")]),
                ("16th", [(1, "end"), (2, "backward hook")]),
                ("16th", [(1, "begin"), (2, "forward hook")]),
                ("eighth.", [(1, "end")]),
                ("eighth", [(1, "begin")]),
                ("eighth", [(1, "end")]),
            ],
        )

    def test_2_4_pure_eighths_vs_sixteenths(self):
        xml = build_xml_from_ly("c8 d e f | c8 d e16 f g a", "s2 | s2", time="2/4")
        self.assertEqual(
            rh_beams(xml, "1"),
            [
                ("eighth", [(1, "begin")]),
                ("eighth", [(1, "continue")]),
                ("eighth", [(1, "continue")]),
                ("eighth", [(1, "end")]),
            ],
        )
        self.assertEqual(
            rh_beams(xml, "2"),
            [
                ("eighth", [(1, "begin")]),
                ("eighth", [(1, "end")]),
                ("16th", [(1, "begin"), (2, "begin")]),
                ("16th", [(1, "continue"), (2, "continue")]),
                ("16th", [(1, "continue"), (2, "continue")]),
                ("16th", [(1, "end"), (2, "end")]),
            ],
        )

    def test_6_8_compound_beats_and_interior_hooks(self):
        xml = build_xml_from_ly("c8 d e f8. g16 a8 | c8 d16 e8. f4 g8", "s2. | s2.", time="6/8")
        self.assertEqual(
            rh_beams(xml, "1"),
            [
                ("eighth", [(1, "begin")]),
                ("eighth", [(1, "continue")]),
                ("eighth", [(1, "end")]),
                ("eighth.", [(1, "begin")]),
                ("16th", [(1, "continue"), (2, "backward hook")]),
                ("eighth", [(1, "end")]),
            ],
        )
        self.assertEqual(
            rh_beams(xml, "2"),
            [
                ("eighth", [(1, "begin")]),
                ("16th", [(1, "continue"), (2, "forward hook")]),
                ("eighth.", [(1, "end")]),
                ("quarter", []),
                ("eighth", []),
            ],
        )

    def test_manual_beams_no_beam_and_grace_ignored(self):
        # 2/4: manual 3-eighth beam + auto 16ths, then \noBeam + \grace with brackets + 16ths.
        xml = build_xml_from_ly(
            "<c e>8[ <d f> <e g>] a16. b32 | c8 d e\\noBeam \\grace { f16[ g] } a16 b",
            "s2 | s2",
            time="2/4",
        )
        self.assertEqual(
            rh_beams(xml, "1"),
            [
                ("eighth", [(1, "begin")]),
                ("eighth", [(1, "continue")]),
                ("eighth", [(1, "end")]),
                ("16th.", [(1, "begin"), (2, "begin")]),
                ("32nd", [(1, "end"), (2, "end"), (3, "backward hook")]),
            ],
        )
        self.assertEqual(
            rh_beams(xml, "2"),
            [
                ("eighth", [(1, "begin")]),
                ("eighth", [(1, "end")]),
                ("eighth", []),
                ("16th", [(1, "begin"), (2, "begin")]),
                ("16th", [(1, "end"), (2, "end")]),
            ],
        )
        # Chord members (<chord/>) must never carry <beam> elements.
        root = ET.fromstring(xml)
        for n in root.findall(".//note"):
            if n.find("chord") is not None:
                self.assertEqual(n.findall("beam"), [])

    def test_manual_beam_across_interior_rest(self):
        xml = build_xml_from_ly("a'16[ r32 fis d8] d4 e2", "s1", time="4/4")
        self.assertEqual(
            rh_beams(xml),
            [
                ("16th", [(1, "begin"), (2, "forward hook")]),
                ("r:32nd", []),
                ("32nd", [(1, "continue"), (2, "backward hook"), (3, "backward hook")]),
                ("eighth", [(1, "end")]),
                ("quarter", []),
                ("half", []),
            ],
        )

    def test_manual_beam_starting_on_rest(self):
        xml = build_xml_from_ly("c8 d r8[ e f g] a4", "s1", time="4/4")
        self.assertEqual(
            rh_beams(xml),
            [
                ("eighth", [(1, "begin")]),
                ("eighth", [(1, "end")]),
                ("r:eighth", []),
                ("eighth", [(1, "begin")]),
                ("eighth", [(1, "continue")]),
                ("eighth", [(1, "end")]),
                ("quarter", []),
            ],
        )

    def test_no_beam_after_rest_leaves_the_note_before(self):
        xml = build_xml_from_ly("c8 d e f r8\\noBeam g a b", "s1", time="4/4")
        self.assertEqual(
            rh_beams(xml),
            [
                ("eighth", [(1, "begin")]),
                ("eighth", [(1, "continue")]),
                ("eighth", [(1, "continue")]),
                ("eighth", [(1, "end")]),
                ("r:eighth", []),
                ("eighth", [(1, "begin")]),
                ("eighth", [(1, "continue")]),
                ("eighth", [(1, "end")]),
            ],
        )

    def test_manual_beam_ending_on_pitched_rest_closes(self):
        xml = build_xml_from_ly("\\autoBeamOff c8[ d e\\rest] f g a b c", "s1", time="4/4")
        self.assertEqual(
            rh_beams(xml),
            [
                ("eighth", [(1, "begin")]),
                ("eighth", [(1, "end")]),
                ("r:eighth", []),
                ("eighth", []),
                ("eighth", []),
                ("eighth", []),
                ("eighth", []),
                ("eighth", []),
            ],
        )

    def test_syncopation_beams_across_the_beat(self):
        xml = build_xml_from_ly("r16 c8 d8 e8 f16", "s2", time="2/4")
        self.assertEqual(
            rh_beams(xml),
            [
                ("r:16th", []),
                ("eighth", [(1, "begin")]),
                ("eighth", [(1, "continue")]),
                ("eighth", [(1, "continue")]),
                ("16th", [(1, "end"), (2, "backward hook")]),
            ],
        )

    def test_manual_beam_follows_change_staff(self):
        # e f g a are written on the lower staff, beamed as one group of four
        # (auto-beaming would split them at the half bar).
        xml = build_xml_from_ly(
            'c8[ d] \\change Staff = "lower" e[ f g a] \\change Staff = "upper" b4',
            "s1",
            time="4/4",
        )
        self.assertEqual(
            rh_beams(xml, staff="2"),
            [
                ("r:quarter", []),
                ("eighth", [(1, "begin")]),
                ("eighth", [(1, "continue")]),
                ("eighth", [(1, "continue")]),
                ("eighth", [(1, "end")]),
                ("r:quarter", []),
            ],
        )

    def test_auto_beam_off_and_on(self):
        xml = build_xml_from_ly("\\autoBeamOff c8 d \\autoBeamOn e f g4 a4", "s1", time="4/4")
        self.assertEqual(
            rh_beams(xml),
            [
                ("eighth", []),
                ("eighth", []),
                ("eighth", [(1, "begin")]),
                ("eighth", [(1, "end")]),
                ("quarter", []),
                ("quarter", []),
            ],
        )

    def test_pickup_bar_alignment(self):
        # 4/4 with \partial 2.: s4 then 4 eighths on beats 3-4 beam together.
        xml = build_xml_from_ly("r4 c8 d e f | g1", "s2. | s1", time="4/4", partial="2.")
        self.assertEqual(
            rh_beams(xml, "0"),
            [
                ("r:quarter", []),
                ("eighth", [(1, "begin")]),
                ("eighth", [(1, "continue")]),
                ("eighth", [(1, "continue")]),
                ("eighth", [(1, "end")]),
            ],
        )

    def test_mid_piece_clef_change(self):
        xml = build_xml_from_ly(
            "c1 | c1 | c1",
            "c,1 | \\clef treble c'2 \\clef bass c,2 | c,1",
            time="4/4",
        )
        root = ET.fromstring(xml)
        m2 = [m for m in root.findall(".//measure") if m.attrib["number"] == "2"][0]
        clefs = [
            (c.attrib.get("number"), c.findtext("sign"), c.findtext("line"))
            for c in m2.findall("attributes/clef")
        ]
        self.assertEqual(clefs, [("2", "G", "2"), ("2", "F", "4")])

    def test_mid_piece_key_change(self):
        xml = build_xml_from_ly(
            "a'1 | \\key a \\major cis''1",
            "a,1 | \\key a \\major a,1",
            time="4/4",
        )
        root = ET.fromstring(xml)
        m2 = [m for m in root.findall(".//measure") if m.attrib["number"] == "2"][0]
        self.assertEqual(m2.findtext("attributes/key/fifths"), "3")

    def test_quintuplet(self):
        xml = build_xml_from_ly(
            "\\tuplet 5/4 { c'16 d' e' f' g' } a'2.",
            "c1",
            time="4/4",
        )
        root = ET.fromstring(xml)
        m1 = [m for m in root.findall(".//measure") if m.attrib["number"] == "1"][0]
        tmods = [
            (tm.findtext("actual-notes"), tm.findtext("normal-notes"))
            for tm in m1.findall("note/time-modification")
        ]
        self.assertEqual(tmods, [("5", "4")] * 5)

    def test_repertoire_scores_have_valid_beam_nesting(self):
        library = json.loads((HERE / "library.json").read_text(encoding="utf-8"))
        for piece in library["pieces"]:
            tree = ET.parse(HERE / "scores" / (piece["id"] + ".musicxml"))
            for m in tree.getroot().findall(".//measure"):
                open_beams = {}
                for note in m.findall("note"):
                    staff = note.findtext("staff", "1")
                    bs = note.findall("beam")
                    if note.find("chord") is not None or note.find("rest") is not None:
                        self.assertEqual(bs, [], f"{piece['id']} bar {m.attrib['number']}")
                    for b in bs:
                        num = int(b.attrib["number"])
                        kind = b.text
                        key = (staff, num)
                        if kind == "begin":
                            self.assertFalse(open_beams.get(key), f"double begin in {piece['id']}")
                            open_beams[key] = True
                        elif kind == "continue":
                            self.assertTrue(open_beams.get(key), f"continue without begin in {piece['id']}")
                        elif kind == "end":
                            self.assertTrue(open_beams.get(key), f"end without begin in {piece['id']}")
                            open_beams[key] = False
                        elif kind in ("forward hook", "backward hook"):
                            self.assertGreaterEqual(num, 2)
                            self.assertFalse(open_beams.get(key))
                        else:
                            self.fail(f"unexpected beam value {kind!r}")
                self.assertFalse(any(open_beams.values()), f"unclosed beam in {piece['id']} bar {m.attrib['number']}")


if __name__ == "__main__":
    unittest.main()
