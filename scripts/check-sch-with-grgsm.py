#!/usr/bin/env python3
"""Decodes SCH bursts in cu8 recordings with gr-gsm and Osmocom, for comparison.

No Cellscope code and no decoder of ours is involved:

- numpy moves the carrier to 0 Hz and reduces the rate to 1 MS/s;
- gr-gsm's receiver finds and demodulates the bursts and counts the frames;
- libosmocoding (gsm0503_sch_decode) decodes the bits gr-gsm delivers;
- the fields are read as in TS 44.018 V19.0.0 figure 9.1.30a.1.

A block counts if Osmocom's parity check passes. The frame number in it must
also be the one that gr-gsm attached to the burst. Only synchronisation bursts
are looked at; everything else is dropped on arrival.

With --sweep, every carrier is tried with several frequency shifts and two filter
widths: gr-gsm misses weak cells with some of them. The checks above keep wrong
results out whatever the setting.

Runs in a container, see docs/testing/validation.md:

  docker run -i --rm --network none -v "$PWD":/w:ro -w /w <image> \
      python3 scripts/check-sch-with-grgsm.py [--sweep] <recording.sigmf-meta> <MHz>...
"""

import ctypes
import json
import sys
import tempfile
from collections import Counter

import numpy as np
import pmt
from gnuradio import blocks, gr, gsm

TRAINING = [int(c) for c in "1011100101100010000001000000111100101101010001010111011000011011"]
RATE = 1_000_000
# Hz. The first width is the one used without --sweep.
SHIFTS = (-600, -300, 0, 300)
WIDTHS = (110e3, 85e3)


class SchSink(gr.basic_block):
    def __init__(self):
        gr.basic_block.__init__(self, "sch_sink", None, None)
        self.message_port_register_in(pmt.intern("in"))
        self.set_msg_handler(pmt.intern("in"), self.handle)
        self.bursts, self.others = [], 0

    def handle(self, message):
        data = bytes(pmt.u8vector_elements(pmt.cdr(message)))
        header, bits = data[:16], data[16:]
        wrong = sum(a != b for a, b in zip(bits[42:106], TRAINING))
        if len(bits) == 148 and wrong <= 6:
            self.bursts.append((int.from_bytes(header[8:12], "big"), bits))
        else:
            self.others += 1


def decode(osmo, bits):
    # Osmocom soft bits: +127 is 0, -127 is 1.
    coded = [(-127 if b else 127) for b in bits[3:42] + bits[106:145]]
    out = (ctypes.c_uint8 * 8)()
    if osmo.gsm0503_sch_decode(out, (ctypes.c_int8 * 78)(*coded)) != 0:
        return None
    o = list(out[:4])
    t1 = (o[0] & 3) << 9 | o[1] << 1 | o[2] >> 7
    t2, t3 = o[2] >> 2 & 31, 10 * ((o[2] & 3) << 1 | o[3] & 1) + 1
    return o[0] >> 2, 51 * ((t3 - t2) % 26) + t3 + 1326 * t1


def main():
    sweep = sys.argv[1] == "--sweep"
    path, *carriers = sys.argv[2 if sweep else 1 :]
    meta = json.load(open(path))
    rate = meta["global"]["core:sample_rate"]
    center = meta["captures"][0]["core:frequency"]
    raw = np.fromfile(path.replace("-meta", "-data"), np.uint8).astype(np.float32)
    x = (raw[0::2] - 127.5 + 1j * (raw[1::2] - 127.5)) / 127.5
    osmo = ctypes.CDLL("libosmocoding.so.0")
    name = path.split("/")[-1].removesuffix(".sigmf-meta")
    settings = [(s, w) for s in SHIFTS for w in WIDTHS] if sweep else [(0, WIDTHS[0])]
    for mhz in carriers:
        for shift, width in settings:
            carrier = float(mhz) * 1e6 + shift
            n = np.arange(len(x))
            s = np.fft.fft(x * np.exp(-2j * np.pi * ((carrier - center) / rate * n % 1)))
            s[abs(np.fft.fftfreq(len(x), 1 / rate)) > width] = 0
            size = round(len(x) / rate * RATE)
            half = size // 2
            y = np.fft.ifft(np.concatenate([s[: size - half], s[-half:]])).astype(np.complex64)
            with tempfile.NamedTemporaryFile(suffix=".cfile") as f:
                (y / abs(y).max()).tofile(f.name)
                graph, sink = gr.top_block(), SchSink()
                source = blocks.file_source(gr.sizeof_gr_complex, f.name, False)
                adapter = gsm.gsm_input(ppm=0, osr=4, fc=float(mhz) * 1e6, samp_rate_in=RATE)
                receiver = gsm.receiver(4, [0], [])
                graph.connect(source, adapter, receiver)
                graph.msg_connect(receiver, "C0", sink, "in")
                graph.run()
            good = [(fn, decode(osmo, b)) for fn, b in sink.bursts]
            cells = Counter(d[0] for fn, d in good if d)
            frames = [d[1] for _, d in good if d]
            agree = sum(d is not None and d[1] == fn for fn, d in good)
            where = f"{mhz} MHz {shift:+} Hz, {width / 1e3:g} kHz" if sweep else f"{mhz} MHz"
            print(
                f"{name} {where}: SCH bursts {len(good)}, parity ok {len(frames)}, "
                f"frame number as gr-gsm {agree}, BSIC {dict(cells)}, "
                f"FN {min(frames, default=None)}..{max(frames, default=None)}, other bursts {sink.others}",
                flush=True,
            )


if __name__ == "__main__":
    main()
