#!/usr/bin/env python3
"""Encodes two made-up BCCH blocks with Osmocom's encoder.

Provides vector set GSM-BCCH-OSMO-1 (docs/testing/validation.md). The payloads
are invented and carry no message: one bit set, which pins the bit order, and
octets that count up in steps of 37. libosmocoding (gsm0503_xcch_encode) does
the Fire code, the convolutional code, the interleaving and the mapping on
bursts. Prints, per block, the 23 octets and the 116 bits e(0) to e(115) of
each of the four bursts.

Runs in the container described in docs/testing/validation.md:

  docker run -i --rm --network none -v "$PWD":/w:ro -w /w cellscope-grgsm-check \\
      python3 scripts/generate-bcch-vectors.py
"""

import ctypes

osmo = ctypes.CDLL("libosmocoding.so.0")
ONE_BIT = bytes([1] + [0] * 22)
COUNTING = bytes((11 + 37 * i) % 256 for i in range(23))

for payload in (ONE_BIT, COUNTING):
    bursts = (ctypes.c_uint8 * 464)()
    if osmo.gsm0503_xcch_encode(bursts, (ctypes.c_uint8 * 23)(*payload)) != 0:
        raise SystemExit("encoder failed")
    print(payload.hex())
    for b in range(4):
        print("".join(map(str, bursts[116 * b : 116 * (b + 1)])))
