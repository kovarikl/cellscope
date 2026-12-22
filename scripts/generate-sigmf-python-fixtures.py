#!/usr/bin/env python3
"""Regenerate fixtures/golden/sigmf-python-{cu8,cf32}.sigmf-{data,meta}.

The metadata is written, and checked against the official schema, by SigMF
Python (https://github.com/sigmf/sigmf-python), which shares no code with
Cellscope. That makes these files an independent test of our reader. The
sample values are arbitrary formulas, not radio signals.

Needs: pip install sigmf==1.16.1
"""
import pathlib

import numpy as np
import sigmf
from sigmf import SigMFFile

out = pathlib.Path(__file__).resolve().parent.parent / "fixtures" / "golden"


def write(name, data, datatype, sample_rate, captures):
    data_path = out / f"{name}.sigmf-data"
    data.tofile(data_path)
    meta = SigMFFile(
        data_file=str(data_path),
        global_info={
            "core:datatype": datatype,
            "core:sample_rate": sample_rate,
            "core:description": "Arbitrary sample values. Not a radio recording.",
            "core:recorder": f"sigmf-python {sigmf.__version__}",
        },
    )
    for start, metadata in captures:
        meta.add_capture(start, metadata=metadata)
    meta.add_annotation(10, 20, metadata={"core:label": "ignored by Cellscope"})
    meta.validate()
    meta.tofile(str(out / f"{name}.sigmf-meta"), overwrite=True)


# 1000 samples; interleaved byte k is (7 k + 3) mod 256. Samples 0-399 and
# 400-699 are at 947.2 MHz with 100 samples lost in between, 700-999 follow
# without a gap at 935.2 MHz.
F, G, T = "core:frequency", "core:global_index", "core:datetime"
write(
    "sigmf-python-cu8",
    ((7 * np.arange(2000) + 3) % 256).astype(np.uint8),
    "cu8",
    2_400_000,
    [
        (0, {F: 947_200_000, G: 0, T: "2026-12-22T10:00:00.000000Z"}),
        (400, {F: 947_200_000, G: 500}),
        (700, {F: 935_200_000, G: 800}),
    ],
)

# 256 samples; sample n is n/256 - (n/512) j. One segment without a frequency.
n = np.arange(256)
write(
    "sigmf-python-cf32",
    (n / 256 - 1j * n / 512).astype("<c8"),
    "cf32_le",
    1_083_333.3333333333,
    [(0, {})],
)
