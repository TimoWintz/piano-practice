#!/usr/bin/env python3
"""Fit the weights in src/notes.rs: how sure a heard note is.

Takes of the repertoire are played on sampled pianos with fluidsynth, some
with pedal, put in a small room with some noise, and heard by
examples/candidates.rs. A logistic regression then learns which candidates
were notes played. Half the segments are only used to check the result.

    apt install fluidsynth fluid-soundfont-gm timgm6mb-soundfont \\
        musescore-general-soundfont-small
    pip install numpy scipy soundfile mido
    cargo build --release -p piano-cli
    cargo build --release -p hearing --example candidates
    python3 crates/hearing/model/fit.py WORKDIR
"""
import json
import random
import subprocess
import sys
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

import mido
import numpy as np
import scipy.signal as ss
import soundfile as sf

ROOT = Path(__file__).resolve().parents[3]
BIN = ROOT / "target/release"
FONTS = [
    "/usr/share/sounds/sf2/FluidR3_GM.sf2",
    "/usr/share/sounds/sf3/MuseScore_General_Lite.sf3",
    "/usr/share/sounds/sf2/TimGM6mb.sf2",
]
FEATURES = "onset sounding late before below_onset below_sound beside above_onset above_sound strongest pitch".split()
# A candidate this near a note played, in seconds, is that note.
NEAR = 0.06


def midi(take, path, rng, beat_ms, pedal):
    """The take as a MIDI file, with dynamics, and pedal every two beats."""
    messages = list(take["messages"])
    if pedal:
        two = int(2000 * beat_ms)
        for t in range(500_000, messages[-1][0], two):
            messages += [[t + 60_000, [0xB0, 64, 127]], [t + two - 20_000, [0xB0, 64, 0]]]
    base = rng.randint(48, 72)
    f = mido.MidiFile(ticks_per_beat=1000)
    track = mido.MidiTrack()
    f.tracks.append(track)
    track.append(mido.MetaMessage("set_tempo", tempo=1_000_000))
    last = 0
    for t, b in sorted(messages, key=lambda m: m[0]):
        if b[0] & 0xF0 == 0x90 and b[2] > 0:
            b = [b[0], b[1], max(20, min(110, b[2] - 62 + base + rng.randint(-10, 10)))]
        t = round(t / 1000)
        track.append(mido.Message.from_bytes(b, time=t - last))
        last = t
    track.append(mido.Message("control_change", control=1, value=0, time=1500))
    f.save(path)


def room(x, rng):
    """A few reflections, a short tail, a microphone's level and noise."""
    ir = np.zeros(10_000)
    ir[0] = 1
    for d, g in ((260, 0.4), (620, 0.3), (1040, 0.2)):
        ir[d + rng.integers(0, 120)] += g * rng.choice([-1, 1])
    ir += rng.normal(size=len(ir)) * np.exp(-np.arange(len(ir)) / 2600) * 0.014
    x = ss.fftconvolve(x, ir)[: len(x)]
    x = x / np.abs(x).max() * rng.uniform(0.05, 0.6)
    hum = ss.lfilter(*ss.butter(1, 60 / 22050, "high"), np.cumsum(rng.normal(size=len(x))))
    noise = hum / hum.std() + rng.normal(size=len(x)) * 0.5
    return x + noise * np.sqrt((x**2).mean()) * 10 ** (-rng.uniform(25, 45) / 20)


def make(work, i, piece, bars):
    """Take `i`: its name and the notes played, as (seconds, pitch)."""
    out = work / f"{i:03}"
    rng = random.Random(i)
    subprocess.run(
        [BIN / "piano", "synth", ROOT / f"repertoire/scores/{piece['id']}.musicxml", bars]
        + ["--tempo", str(piece["tempo"]), "--jitter-ms", "12", "--hand-lag-ms", "6"]
        + ["--seed", str(i + 1), "-o", f"{out}.json"],
        check=True,
        capture_output=True,
    )
    take = json.loads(Path(f"{out}.json").read_text())
    if not Path(f"{out}.wav").exists():
        midi(take, f"{out}.mid", rng, 60000 / piece["tempo"], i % 3 == 0)
        reverb = "yes" if i % 2 else "no"
        subprocess.run(
            ["fluidsynth", "-ni", "-q", "-r", "44100", "-g", "0.8", "-o", f"synth.reverb.active={reverb}"]
            + ["-o", "synth.chorus.active=no", "-F", f"{out}-dry.wav", FONTS[i // 2 % 3], f"{out}.mid"],
            check=True,
            capture_output=True,
        )
        x, rate = sf.read(f"{out}-dry.wav")
        sf.write(f"{out}.wav", room(x.mean(1), np.random.default_rng(i)), rate, "PCM_16")
        Path(f"{out}-dry.wav").unlink()
    played = [(t / 1e6, b[1]) for t, b in take["messages"] if b[0] & 0xF0 == 0x90 and b[2] > 0]
    return f"{out}.wav", played


def candidates(work, takes):
    """By pass: features, whether played, and whether the take is for checking."""
    with ThreadPoolExecutor(4) as pool:
        run = lambda k: subprocess.run([BIN / "examples/candidates", *list(takes)[k::4]], check=True, capture_output=True, text=True).stdout
        lines = "".join(pool.map(run, range(4))).splitlines()
    heard = {}
    for line in lines:
        name, wav, at, pitch, *f = line.split()
        heard.setdefault((name, wav), []).append((float(at), int(pitch), [float(v) for v in f]))
    out = {}
    for (name, wav), found in heard.items():
        x, y, check, lost = out.setdefault(name, ([], [], [], [0]))
        used = set()
        for t, p in takes[wav]:
            near = [(c[2][0], k) for k, c in enumerate(found) if c[1] == p and k not in used and abs(c[0] - t) < NEAR]
            if near:
                used.add(max(near)[1])
            else:
                lost[0] += 1
        x += [c[2] for c in found]
        y += [k in used for k in range(len(found))]
        check += [int(Path(wav).stem) % 2 == 1] * len(found)
    return {n: (np.array(x), np.array(y), np.array(c), l[0]) for n, (x, y, c, l) in out.items()}


def fit(x, y):
    """Logistic regression, by Newton's method with a slight ridge."""
    x = np.hstack([x, np.ones((len(x), 1))])
    w = np.zeros(x.shape[1])
    ridge = np.eye(len(w)) * 0.05
    for _ in range(30):
        p = 1 / (1 + np.exp(-x @ w))
        w -= np.linalg.solve((x * (p * (1 - p))[:, None]).T @ x + ridge, x.T @ (p - y) + ridge @ w)
    return w


def main():
    work = Path(sys.argv[1])
    work.mkdir(parents=True, exist_ok=True)
    rng = random.Random(1)
    jobs = []
    for piece in json.loads((ROOT / "repertoire/library.json").read_text())["pieces"]:
        bars = [s["bars"] for s in piece["segments"] if s["bars"] != "all"]
        jobs += [(piece, b) for b in rng.sample(bars, min(2, len(bars)))]
    rng.shuffle(jobs)
    with ThreadPoolExecutor(4) as pool:
        takes = dict(pool.map(lambda j: make(work, j[0], *j[1]), enumerate(jobs)))
    for name, (x, y, check, lost) in candidates(work, takes).items():
        w = fit(x[~check], y[~check])
        sure = 1 / (1 + np.exp(-(x @ w[:-1] + w[-1])))
        print(f"{name}: {len(takes)} takes, {y.sum()} notes heard, {lost} not; on the takes kept apart:")
        for at in (0.1, 0.3, 0.5, 0.7, 0.9):
            said = sure[check] >= at
            right = (said & y[check]).sum()
            print(f"  sure {at}: {right / y[check].sum():.1%} of the notes heard, {(said & ~y[check]).sum()} of {said.sum()} not played")
        print("    weights: [" + ", ".join(f"{v:.2f}" for v in w[:-1]) + "],")
        print(f"    bias: {w[-1]:.2f},")
        print("    // " + " ".join(FEATURES))


if __name__ == "__main__":
    main()
