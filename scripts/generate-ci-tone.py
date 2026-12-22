#!/usr/bin/env python3
"""Regenerate fixtures/synthetic/ci-tone.{sigmf-data,sigmf-meta}.

A noise-free complex tone at exactly +sample_rate/4: the phase advances 90
degrees per sample, so four (I, Q) byte pairs repeat forever. The byte values
63 and 192 are symmetric about 127.5. This is NOT a GSM signal.
"""
import hashlib
import json
import pathlib

SAMPLES = 4096
# 45, 135, 225, 315 degrees.
CYCLE = bytes([192, 192, 63, 192, 63, 63, 192, 63])

out = pathlib.Path(__file__).resolve().parent.parent / "fixtures" / "synthetic"
data = CYCLE * (SAMPLES // 4)
meta = {
    "global": {
        "core:datatype": "cu8",
        "core:version": "1.2.6",
        "core:sample_rate": 1_000_000,
        "core:sha512": hashlib.sha512(data).hexdigest(),
        "core:description": "Synthetic, noise-free tone at +250 kHz "
        "(+sample_rate/4), 4096 samples. Not a radio recording; not GSM.",
        "core:recorder": "scripts/generate-ci-tone.py",
        "core:author": "Lukáš Kovařík",
    },
    "captures": [{"core:sample_start": 0}],
    "annotations": [],
}
(out / "ci-tone.sigmf-data").write_bytes(data)
(out / "ci-tone.sigmf-meta").write_text(
    json.dumps(meta, indent=2, ensure_ascii=False) + "\n", encoding="utf-8"
)
