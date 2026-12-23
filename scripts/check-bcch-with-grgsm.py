#!/usr/bin/env python3
"""Decodes BCCH blocks in cu8 recordings with gr-gsm and Osmocom, for comparison.

No Cellscope code and no decoder of ours is involved:

- numpy moves the carrier to 0 Hz and reduces the rate to 1 MS/s;
- gr-gsm's receiver finds and demodulates the bursts and counts the frames;
- libosmocoding (gsm0503_xcch_decode) decodes the bits gr-gsm delivers.

Only frames 2 to 5 of each 51-multiframe (BCCH Norm, TS 45.002 V19.0.0 clause 7
Table 3) are kept, and the synchronisation bursts (frames 1, 11, ..., 41), which
tell the cells on a channel apart. Bursts of all other frames, which may carry paging,
are dropped on arrival, unseen and undecoded.

Prints one line per block whose four bursts arrived: recording, MHz, number of
the first frame, 23 octets in hex, or "-" if the Fire code check failed, and the
BSIC from frame 1. If that burst is missing, the BSIC of the other
synchronisation bursts of the run if they all agree, else "-".
THE OUTPUT IDENTIFIES CELLS. Keep it in fixtures/local/, never in Git.

Runs in a container, see docs/testing/validation.md:

  docker run -i --rm --network none -v "$PWD":/w:ro -w /w <image> \
      python3 scripts/check-bcch-with-grgsm.py <recording.sigmf-meta> <MHz>...
"""

import ctypes
import json
import sys
import tempfile

import numpy as np
import pmt
from gnuradio import blocks, gr, gsm

RATE = 1_000_000


class BcchSink(gr.basic_block):
    def __init__(self):
        gr.basic_block.__init__(self, "bcch_sink", None, None)
        self.message_port_register_in(pmt.intern("in"))
        self.set_msg_handler(pmt.intern("in"), self.handle)
        self.bursts = {}

    def handle(self, message):
        data = bytes(pmt.u8vector_elements(pmt.cdr(message)))
        frame = int.from_bytes(data[8:12], "big")
        if frame % 51 in (1, 2, 3, 4, 5, 11, 21, 31, 41) and data[3] == 0 and len(data) == 16 + 148:
            self.bursts[frame] = data[16:]


def decode(osmo, bursts):
    # e(0) to e(115) of each burst (TS 45.002 Table 5.2.3-1). Osmocom soft
    # bits: +127 is 0, -127 is 1.
    coded = [-127 if b else 127 for bits in bursts for b in bits[3:61] + bits[87:145]]
    octets = (ctypes.c_uint8 * 23)()
    errors, total = ctypes.c_int(), ctypes.c_int()
    result = osmo.gsm0503_xcch_decode(
        octets, (ctypes.c_int8 * 464)(*coded), ctypes.byref(errors), ctypes.byref(total)
    )
    return bytes(octets).hex() if result == 0 else "-"


def decode_bsic(osmo, bits):
    coded = [(-127 if b else 127) for b in bits[3:42] + bits[106:145]]
    out = (ctypes.c_uint8 * 8)()
    ok = osmo.gsm0503_sch_decode(out, (ctypes.c_int8 * 78)(*coded)) == 0
    return out[0] >> 2 if ok else "-"


def main():
    path, *carriers = sys.argv[1:]
    meta = json.load(open(path))
    rate = meta["global"]["core:sample_rate"]
    center = meta["captures"][0]["core:frequency"]
    raw = np.fromfile(path.replace("-meta", "-data"), np.uint8).astype(np.float32)
    x = (raw[0::2] - 127.5 + 1j * (raw[1::2] - 127.5)) / 127.5
    osmo = ctypes.CDLL("libosmocoding.so.0")
    name = path.split("/")[-1].removesuffix(".sigmf-meta")
    for mhz in carriers:
        n = np.arange(len(x))
        s = np.fft.fft(x * np.exp(-2j * np.pi * ((float(mhz) * 1e6 - center) / rate * n % 1)))
        s[abs(np.fft.fftfreq(len(x), 1 / rate)) > 110e3] = 0
        size = round(len(x) / rate * RATE)
        half = size // 2
        y = np.fft.ifft(np.concatenate([s[: size - half], s[-half:]])).astype(np.complex64)
        with tempfile.NamedTemporaryFile(suffix=".cfile") as f:
            (y / abs(y).max()).tofile(f.name)
            graph, sink = gr.top_block(), BcchSink()
            source = blocks.file_source(gr.sizeof_gr_complex, f.name, False)
            adapter = gsm.gsm_input(ppm=0, osr=4, fc=float(mhz) * 1e6, samp_rate_in=RATE)
            receiver = gsm.receiver(4, [0], [])
            graph.connect(source, adapter, receiver)
            graph.msg_connect(receiver, "C0", sink, "in")
            graph.run()
        bsics = {f: decode_bsic(osmo, b) for f, b in sink.bursts.items() if f % 51 % 10 == 1}
        known = set(bsics.values()) - {"-"}
        fallback = known.pop() if len(known) == 1 else "-"
        for first in sorted(f for f in sink.bursts if f % 51 == 2):
            block = [sink.bursts.get(first + i) for i in range(4)]
            if None not in block:
                bsic = bsics.get(first - 1, "-")
                bsic = fallback if bsic == "-" else bsic
                print(f"BCCH {name} {mhz} {first} {decode(osmo, block)} {bsic}", flush=True)


if __name__ == "__main__":
    main()
