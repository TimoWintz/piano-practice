#!/usr/bin/env python3
"""Write basic-pitch.bin and golden.bin from Basic Pitch's ONNX model.

    pip download --no-deps basic-pitch==0.4.0 && unzip basic_pitch-*.whl
    pip install onnx onnxruntime numpy
    python convert.py basic_pitch/saved_models/icassp_2022/nmp.onnx

basic-pitch.bin holds the weights as little-endian f32, in the order
src/net.rs reads them. golden.bin holds what onnxruntime makes of the test
signal of tests/net.rs, for a few frames: onsets, then notes.
"""
import sys
from pathlib import Path

import numpy as np
import onnx
import onnxruntime
from onnx import numpy_helper

HERE = Path(__file__).parent
SAMPLES = 43844
FRAMES = [5, 40, 41, 42, 90, 130, 131, 168]


def main(path):
    graph = onnx.load(path).graph
    init = {i.name: numpy_helper.to_array(i) for i in graph.initializer}
    convs = [n for n in graph.node if n.op_type == "Conv"]
    by_shape = {}
    for n in convs:
        by_shape.setdefault(init[n.input[1]].shape, (init[n.input[1]], init[n.input[2]]))
    # The two CQT kernels only enter as a magnitude: their order and sign
    # do not matter.
    cqt = []
    for n in convs:
        w = init[n.input[1]]
        if w.shape == (36, 1, 1, 256) and not any(w is c for c in cqt):
            cqt.append(w)
    assert len(cqt) == 2
    sqrt_lengths = next(v for k, v in init.items() if v.shape == (309, 1, 1))
    batch_norm = [float(v[0]) for k, v in init.items() if "batch_normalization/" in k and v.shape == (1,)]
    scale, offset = max(batch_norm), min(batch_norm)
    out = [cqt[0], cqt[1], by_shape[(1, 1, 1, 256)][0], sqrt_lengths, np.array([scale, offset])]
    for shape in [(8, 8, 3, 39), (1, 8, 5, 5), (32, 1, 7, 7), (1, 32, 7, 3), (32, 8, 5, 5), (1, 33, 3, 3)]:
        w, b = by_shape[shape]
        out += [w, np.broadcast_to(b, (shape[0],))]
    data = np.concatenate([a.astype("<f4").ravel() for a in out])
    (HERE / "basic-pitch.bin").write_bytes(data.tobytes())

    t = np.arange(SAMPLES) / 22050
    x = np.zeros(SAMPLES)
    for start, f in [(0.2, 261.63), (0.5, 329.63), (0.5, 110.0), (1.1, 440.0), (1.5, 82.41)]:
        s = np.maximum(t - start, 0)
        for h in range(1, 6):
            x += (t >= start) * np.exp(-3 * s) * np.sin(2 * np.pi * f * h * s) / h**1.5 * 0.2
    session = onnxruntime.InferenceSession(path)
    onset, note = session.run(
        ["StatefulPartitionedCall:2", "StatefulPartitionedCall:1"],
        {session.get_inputs()[0].name: x.astype(np.float32)[None, :, None]},
    )
    golden = np.concatenate([onset[0][FRAMES].ravel(), note[0][FRAMES].ravel()])
    (HERE / "golden.bin").write_bytes(golden.astype("<f4").tobytes())
    print(len(data), "weights;", "onsets up to", onset.max())


main(sys.argv[1])
